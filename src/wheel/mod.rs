//! The drag wheel: Ctrl-drag files anywhere and drop them on a format in a ring
//! at the pointer; Tab turns it over to its tools. Its window is blank until a
//! real file drag reaches it.
//!
//! Nothing runs until Ctrl goes down: a keyboard hook says so, and a timer of
//! the app's then watches for a drag until Ctrl and the button are up again.

mod gesture;
mod layout;
mod look;
mod window;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LBUTTON, VK_LCONTROL, VK_LWIN, VK_RBUTTON, VK_RCONTROL,
    VK_RWIN, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowThreadProcessId, HC_ACTION, KBDLLHOOKSTRUCT,
    LLKHF_ALTDOWN, SM_CXDRAG, SM_CYDRAG, SM_SWAPBUTTON, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WindowFromPoint,
};

use crate::clipboard::dragout;
use crate::config::Theme;
use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::monitors;
use crate::render::device::RenderDevice;
use crate::window::foreground;
use crate::window::keyhook::KeyHook;
use gesture::{Act, Gesture, Look, opening_distance};
use window::Wheel;

/// How often the timer looks while Ctrl is held.
pub const TICK_MS: u32 = 30;
/// Ticks the ring stays after the button is up: the timer can see that before
/// OLE has delivered the drop, and a window taken away then loses it.
const LINGER: u32 = 10;

static TX: Mutex<Option<EventSender>> = Mutex::new(None);
/// Ctrl is down, so its repeats say nothing new.
static HELD: AtomicBool = AtomicBool::new(false);
/// Esc went down since the last tick: a quick press can fall between two.
static ESCAPED: AtomicBool = AtomicBool::new(false);
/// A ring is on the screen. Only then is Tab kept from the program below, and
/// one that was kept until it is let go.
static SHOWN: AtomicBool = AtomicBool::new(false);
/// Tab was pressed since the last tick: the ring turns over.
static FLIP: AtomicBool = AtomicBool::new(false);
static KEPT: Kept = Kept::new();

/// Says whether a ring is on the screen.
fn set_shown(shown: bool) {
    if shown {
        // A Tab for the ring before this one is old news.
        FLIP.store(false, Ordering::Relaxed);
    }
    SHOWN.store(shown, Ordering::Relaxed);
}

/// Whether this key message is the first of a Ctrl hold. `was_down` is whether
/// Ctrl was down before it: a release we never heard must not mute Ctrl once.
fn goes_down(vk: u32, message: u32, was_down: bool, held: &AtomicBool) -> bool {
    let ctrl = [VK_CONTROL, VK_LCONTROL, VK_RCONTROL].iter().any(|k| u32::from(k.0) == vk);
    if !ctrl {
        return false;
    }
    match message {
        // Swapped first, so that it is held whatever `was_down` says.
        WM_KEYDOWN | WM_SYSKEYDOWN => !held.swap(true, Ordering::Relaxed) || !was_down,
        WM_KEYUP | WM_SYSKEYUP => {
            held.store(false, Ordering::Relaxed);
            false
        }
        _ => false,
    }
}

/// Notes an Esc for the next tick. One from before this Ctrl hold is old news.
fn note_escape(vk: u32, message: u32, ctrl_went_down: bool, escaped: &AtomicBool) {
    if ctrl_went_down {
        escaped.store(false, Ordering::Relaxed);
    } else if vk == u32::from(VK_ESCAPE.0) && matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN) {
        escaped.store(true, Ordering::Relaxed);
    }
}

/// What a key message is to the ring.
#[derive(Debug, PartialEq)]
enum Tab {
    /// Not the ring's: the program below gets it.
    Passed,
    Kept,
    /// Kept, and the ring turns over.
    Turns,
}

/// A key message, as far as Tab goes.
#[derive(Clone, Copy)]
struct Key {
    vk: u32,
    message: u32,
    alt: bool,
    win: bool,
    /// The programs know this key as held, which they don't of a Tab we kept.
    was_down: bool,
    /// When it came, in ms; starts again from zero after 49 days.
    time: u32,
}

/// The Tab that was kept from the programs and is still down.
struct Kept {
    down: AtomicBool,
    /// When it last said so.
    time: AtomicU32,
}

impl Kept {
    const fn new() -> Kept {
        Kept { down: AtomicBool::new(false), time: AtomicU32::new(0) }
    }
}

/// Longer than Windows waits before a held key repeats, but for some settings of
/// Filter Keys, where a held Tab may count twice. A Tab that comes later was let
/// go where we don't hear it: at the lock screen, or a UAC prompt.
const REPEAT_MS: u32 = 1500;

/// Whose key message this is.
fn tab(key: Key, shown: bool, kept: &Kept) -> Tab {
    if key.vk != u32::from(VK_TAB.0) {
        return Tab::Passed;
    }
    match key.message {
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let since = key.time.wrapping_sub(kept.time.swap(key.time, Ordering::Relaxed));
            // Held on, it stays ours whatever became of the ring: the program
            // below has not seen it go down.
            if kept.down.swap(false, Ordering::Relaxed) && since <= REPEAT_MS {
                kept.down.store(true, Ordering::Relaxed);
                return Tab::Kept;
            }
            if !shown || key.alt || key.win || key.message == WM_SYSKEYDOWN {
                return Tab::Passed;
            }
            // Held since before the ring, it is no press for it, and its release
            // is the program's.
            if key.was_down {
                return Tab::Kept;
            }
            kept.down.store(true, Ordering::Relaxed);
            Tab::Turns
        }
        WM_KEYUP | WM_SYSKEYUP if kept.down.swap(false, Ordering::Relaxed) => Tab::Kept,
        _ => Tab::Passed,
    }
}

unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for this action Windows passes a KBDLLHOOKSTRUCT.
        let key = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        // In a low-level hook the keys' state does not count this message yet.
        let went_down = goes_down(key.vkCode, wparam.0 as u32, down(VK_CONTROL), &HELD);
        note_escape(key.vkCode, wparam.0 as u32, went_down, &ESCAPED);
        if went_down {
            if let Some(tx) = TX.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                tx.send(AppEvent::CtrlDown);
            }
        }
        if key.vkCode == u32::from(VK_TAB.0) {
            let win = down(VK_LWIN) || down(VK_RWIN);
            let (alt, was_down) = (key.flags.contains(LLKHF_ALTDOWN), down(VK_TAB));
            let key = Key { vk: key.vkCode, message: wparam.0 as u32, alt, win, was_down, time: key.time };
            let tab = tab(key, SHOWN.load(Ordering::Relaxed), &KEPT);
            if tab == Tab::Turns {
                FLIP.store(true, Ordering::Relaxed);
            }
            if tab != Tab::Passed {
                return LRESULT(1);
            }
        }
    }
    // All else is passed on: the wheel only listens.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Sends `CtrlDown` once for every time Ctrl is pressed, until dropped.
pub fn watch(tx: EventSender) -> Result<KeyHook, String> {
    *TX.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
    HELD.store(false, Ordering::Relaxed);
    KEPT.down.store(false, Ordering::Relaxed);
    KeyHook::start("drag-wheel", on_key)
}

/// Whether to look out for a drag now: not over a game or a fullscreen app,
/// and not for a drag of our own.
pub fn wanted() -> bool {
    if dragout::running() || monitors::game_holds_screen() {
        return false;
    }
    let Some(screen) = monitors::cursor_monitor().map(|m| m.rect) else { return false };
    // SAFETY: a plain query.
    let front = unsafe { GetForegroundWindow() };
    // A maximised window can cover the screen too, so ask what hides the island.
    !(monitors::fills_its_screen(front) && foreground::screen_state(&foreground::app_windows(screen), screen).0)
}

fn down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: a plain query.
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

/// Whether the mouse's main button is down.
fn button_down() -> bool {
    // SAFETY: a plain query. The keys' state is of the physical buttons.
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    down(if swapped { VK_RBUTTON } else { VK_LBUTTON })
}

/// Whether the window at this point is one of this program's.
fn over_our_window(at: POINT) -> bool {
    let mut pid = 0;
    // SAFETY: plain queries; no window gives no process.
    unsafe { GetWindowThreadProcessId(WindowFromPoint(at), Some(&mut pid)) };
    pid == std::process::id()
}

/// What a tick sees, and how far the pointer may move in a click. `starting`:
/// no press is being followed yet. `None` when the pointer can't be read.
fn look(starting: bool) -> Option<(Look, (i32, i32))> {
    let mut at = POINT::default();
    // SAFETY: plain queries.
    let drag_px = unsafe {
        GetCursorPos(&mut at).ok()?;
        (GetSystemMetrics(SM_CXDRAG), GetSystemMetrics(SM_CYDRAG))
    };
    let button = button_down();
    let ours = button && starting && over_our_window(at);
    let escape = ESCAPED.swap(false, Ordering::Relaxed) || down(VK_ESCAPE);
    Some((Look { ctrl: down(VK_CONTROL), button, escape, ours, at: (at.x, at.y) }, drag_px))
}

/// The ticks left before the ring goes, after `act`; `None` takes it away now.
/// `held`: the drag ends on the ring, which must stay until OLE has dropped or
/// left. Taken away sooner, the release could reach the folder below and copy.
fn linger(act: &Act, held: bool, left: u32) -> Option<u32> {
    match act {
        Act::Open(_) => Some(0),
        Act::Close if held => Some(LINGER),
        Act::Close => None,
        _ if left == 1 => None,
        _ => Some(left.saturating_sub(1)),
    }
}

/// Whether a Tab still turns the ring. Not once the button is up: the drop on its
/// way is for what the user saw.
fn turns(flip: bool, look: &Look) -> bool {
    flip && look.button && !look.escape
}

/// The drag being watched, and its ring.
#[derive(Default)]
pub struct Drag {
    gesture: Gesture,
    wheel: Option<Wheel>,
    /// Ticks until the ring of an ended drag goes; 0 while the drag is on.
    left: u32,
}

impl Drag {
    /// One tick of the timer. True when the timer may end.
    pub fn tick(&mut self, dev: &RenderDevice, theme: &Theme, tx: &EventSender) -> bool {
        // The pointer can't be read on a locked screen: nothing to watch there.
        let Some((look, drag_px)) = look(self.gesture.starting()) else {
            *self = Drag::default();
            return true;
        };
        let monitor = look.button.then(monitors::cursor_monitor).flatten();
        let act = self.gesture.step(look, opening_distance(drag_px, monitor.as_ref().map_or(1.0, |m| m.scale)));
        // Esc ends the drag with no drop to wait for.
        let held = !look.escape && self.wheel.as_ref().is_some_and(|w| w.holds(look.at));
        match linger(&act, held, self.left) {
            Some(left) => self.left = left,
            None => (self.wheel, self.left) = (None, 0),
        }
        if let Act::Open(at) = act {
            // The old window first: one drop target at a time.
            self.wheel = None;
            self.wheel = monitor
                .and_then(|m| Wheel::open(dev, theme, at, &m, tx.clone()).inspect_err(|e| log::debug(&format!("wheel: not opened: {e}"))).ok());
        }
        if turns(FLIP.swap(false, Ordering::Relaxed), &look) {
            if let Some(wheel) = &self.wheel {
                wheel.turn();
            }
        }
        act == Act::Stop && self.left == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_ctrl_is_told_once() {
        let held = AtomicBool::new(false);
        let ctrl = u32::from(VK_LCONTROL.0);
        assert!(goes_down(ctrl, WM_KEYDOWN, false, &held));
        assert!(!goes_down(ctrl, WM_KEYDOWN, true, &held));
        assert!(!goes_down(u32::from(VK_ESCAPE.0), WM_KEYDOWN, false, &held));
        assert!(!goes_down(ctrl, WM_KEYUP, true, &held));
        assert!(goes_down(ctrl, WM_KEYDOWN, false, &held));
    }

    #[test]
    fn a_ctrl_whose_release_was_missed_is_told_again() {
        // Let go on the lock screen or in a program we can't hear.
        let held = AtomicBool::new(true);
        assert!(goes_down(u32::from(VK_LCONTROL.0), WM_KEYDOWN, false, &held));
    }

    #[test]
    fn a_quick_escape_waits_for_the_next_tick() {
        let escaped = AtomicBool::new(false);
        let (esc, ctrl) = (u32::from(VK_ESCAPE.0), u32::from(VK_LCONTROL.0));
        note_escape(esc, WM_KEYDOWN, false, &escaped);
        note_escape(esc, WM_KEYUP, false, &escaped);
        assert!(escaped.load(Ordering::Relaxed));
        // The next hold of Ctrl starts afresh.
        note_escape(ctrl, WM_KEYDOWN, true, &escaped);
        assert!(!escaped.load(Ordering::Relaxed));
    }

    const TAB: Key = Key { vk: VK_TAB.0 as u32, message: WM_KEYDOWN, alt: false, win: false, was_down: false, time: 1000 };
    const TAB_UP: Key = Key { message: WM_KEYUP, ..TAB };

    #[test]
    fn tab_turns_the_ring_once_and_is_kept_from_the_program_below() {
        let kept = Kept::new();
        assert_eq!(tab(TAB, true, &kept), Tab::Turns);
        assert_eq!(tab(TAB, true, &kept), Tab::Kept);
        assert_eq!(tab(TAB, true, &kept), Tab::Kept);
        assert_eq!(tab(TAB_UP, true, &kept), Tab::Kept);
        // The next press turns it again; its release comes after the drop.
        assert_eq!(tab(TAB, true, &kept), Tab::Turns);
        assert_eq!(tab(TAB_UP, false, &kept), Tab::Kept);
        assert_eq!(tab(TAB_UP, true, &kept), Tab::Passed);
    }

    #[test]
    fn a_kept_tab_stays_kept_until_it_is_let_go() {
        // The ring goes while Tab is held: the program below must not get Ctrl+Tab.
        let kept = Kept::new();
        assert_eq!(tab(TAB, true, &kept), Tab::Turns);
        for n in 1..100 {
            assert_eq!(tab(Key { time: 1000 + n * 33, ..TAB }, false, &kept), Tab::Kept);
        }
        // Alt or Win going down meanwhile makes no Alt+Tab of it.
        assert_eq!(tab(Key { message: WM_SYSKEYDOWN, alt: true, time: 4400, ..TAB }, false, &kept), Tab::Kept);
        assert_eq!(tab(Key { win: true, time: 4500, ..TAB }, true, &kept), Tab::Kept);
        // However late it is let go.
        assert_eq!(tab(Key { message: WM_SYSKEYUP, alt: true, time: 90_000, ..TAB }, false, &kept), Tab::Kept);
        assert_eq!(tab(Key { time: 90_100, ..TAB }, false, &kept), Tab::Passed);
    }

    #[test]
    fn a_kept_tab_whose_release_was_missed_takes_no_later_one() {
        let kept = Kept::new();
        assert_eq!(tab(TAB, true, &kept), Tab::Turns);
        assert_eq!(tab(Key { time: 1000 + REPEAT_MS + 1, ..TAB }, false, &kept), Tab::Passed);
        assert_eq!(tab(Key { time: 2600, was_down: true, ..TAB_UP }, false, &kept), Tab::Passed);
        // On another ring it is a press like any.
        assert_eq!(tab(TAB, true, &kept), Tab::Turns);
        assert_eq!(tab(Key { time: 9000, ..TAB }, true, &kept), Tab::Turns);
    }

    #[test]
    fn a_held_tab_is_known_when_the_clock_starts_again() {
        let kept = Kept::new();
        assert_eq!(tab(Key { time: u32::MAX - 10, ..TAB }, true, &kept), Tab::Turns);
        assert_eq!(tab(Key { time: 20, ..TAB }, true, &kept), Tab::Kept);
        assert_eq!(tab(Key { time: 20 + REPEAT_MS + 1, ..TAB }, true, &kept), Tab::Turns);
    }

    #[test]
    fn programs_get_tab_as_always_without_a_ring() {
        let kept = Kept::new();
        assert_eq!(tab(TAB, false, &kept), Tab::Passed);
        assert_eq!(tab(Key { was_down: true, ..TAB }, false, &kept), Tab::Passed);
        // Held since before the ring: it turns nothing, and the release is the program's.
        assert_eq!(tab(Key { was_down: true, ..TAB }, true, &kept), Tab::Kept);
        assert_eq!(tab(Key { was_down: true, ..TAB_UP }, true, &kept), Tab::Passed);
    }

    #[test]
    fn alt_tab_win_tab_and_other_keys_work_while_a_ring_is_shown() {
        let kept = Kept::new();
        // With Ctrl down too, Alt+Tab's message is a plain one.
        for message in [WM_SYSKEYDOWN, WM_KEYDOWN] {
            assert_eq!(tab(Key { message, alt: true, ..TAB }, true, &kept), Tab::Passed);
        }
        assert_eq!(tab(Key { win: true, ..TAB }, true, &kept), Tab::Passed);
        for message in [WM_SYSKEYUP, WM_KEYUP] {
            assert_eq!(tab(Key { message, alt: true, was_down: true, ..TAB }, true, &kept), Tab::Passed);
        }
        for vk in [u32::from(VK_LCONTROL.0), u32::from(VK_ESCAPE.0), 0x41] {
            assert_eq!(tab(Key { vk, ..TAB }, true, &kept), Tab::Passed);
            assert_eq!(tab(Key { vk, ..TAB_UP }, true, &kept), Tab::Passed);
        }
    }

    #[test]
    fn a_tab_after_the_release_changes_nothing() {
        let on = Look { ctrl: true, button: true, escape: false, ours: false, at: (0, 0) };
        assert!(turns(true, &on) && turns(true, &Look { ctrl: false, ..on }));
        assert!(!turns(false, &on));
        assert!(!turns(true, &Look { button: false, ..on }));
        assert!(!turns(true, &Look { escape: true, ..on }));
    }

    #[test]
    fn the_ring_outlasts_the_button_only_when_the_release_is_on_it() {
        assert_eq!(linger(&Act::Close, true, 0), Some(LINGER));
        assert_eq!(linger(&Act::Stop, false, LINGER), Some(LINGER - 1));
        assert_eq!(linger(&Act::Nothing, false, 1), None);
        // No drop to wait for: a window left there would swallow clicks.
        assert_eq!(linger(&Act::Close, false, 0), None);
        assert_eq!(linger(&Act::Nothing, false, 0), Some(0));
    }
}
