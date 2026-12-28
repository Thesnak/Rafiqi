//! Rafiqi: a small character who comes down under the island with a prayer,
//! azkar, reminder or timer popup, and otherwise walks on the desktop and has
//! a house there. What he does under the island is decided here (pure), his
//! window there is in `window.rs`; `walk.rs` and `desktop.rs` are the same
//! two for the desktop.

mod art;
pub mod custom;
pub mod desktop;
pub mod panel;
mod sheet;
mod walk;
mod window;

pub use window::{hide, show};

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::popups::PopupKind;

/// Until when his reminders are quiet, and when the last adhan was; in the
/// clock of `now_ms`, 0 is never.
static QUIET: AtomicU64 = AtomicU64::new(0);
static ADHAN: AtomicU64 = AtomicU64::new(0);
/// Whom he says hello to.
static NAME: Mutex<String> = Mutex::new(String::new());
/// How long after an adhan he offers to say it again.
const AGAIN_MS: u64 = 15 * 60_000;

fn now_ms() -> u64 {
    unsafe { windows::Win32::System::SystemInformation::GetTickCount64() }
}

/// Quiet for so many minutes; 0 ends it.
pub fn be_quiet(minutes: u64) {
    QUIET.store(if minutes == 0 { 0 } else { now_ms() + minutes * 60_000 }, Ordering::Relaxed);
}

pub fn is_quiet() -> bool {
    now_ms() < QUIET.load(Ordering::Relaxed)
}

pub fn adhan_was() {
    ADHAN.store(now_ms(), Ordering::Relaxed);
}

fn just_prayed_for() -> bool {
    let at = ADHAN.load(Ordering::Relaxed);
    at != 0 && now_ms() - at < AGAIN_MS
}

pub fn call_them(name: &str) {
    *NAME.lock().unwrap_or_else(|e| e.into_inner()) = name.trim().to_owned();
}

pub fn hello() -> String {
    let name = NAME.lock().unwrap_or_else(|e| e.into_inner());
    if name.is_empty() { "السلام عليكم".into() } else { format!("السلام عليكم يا {name}") }
}

/// His height, in DIPs.
pub const HEIGHT: f32 = 170.0;
/// How long he takes to come down, and to go back up.
const COME_MS: u64 = 300;
const LEAVE_MS: u64 = 200;
/// A frame of any of his movements.
const FRAME_MS: u64 = 125;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Waves, says it, then stands.
    Greet,
    /// The timer ran out.
    Cheer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Idle,
    Wave,
    Talk,
    Celebrate,
}

/// What he does for a popup; the passing ones (volume and so on) aren't his.
pub fn act_of(k: &PopupKind) -> Option<Act> {
    match k {
        PopupKind::Prayer(crate::prayer::Kind::Cheer) => Some(Act::Cheer),
        PopupKind::Prayer(_) | PopupKind::Reminder { .. } => Some(Act::Greet),
        PopupKind::Timer { .. } => Some(Act::Cheer),
        _ => None,
    }
}

/// The movement and its frame, `ms` after he appeared.
pub fn pose(act: Act, ms: u64) -> (Move, usize) {
    let (m, since) = match act {
        Act::Greet if ms < 1000 => (Move::Wave, ms),
        Act::Greet if ms < 3000 => (Move::Talk, ms - 1000),
        Act::Cheer if ms < 2000 => (Move::Celebrate, ms),
        _ => return (Move::Idle, 0),
    };
    (m, (since / FRAME_MS) as usize % 8)
}

/// How much of him shows (0..=1), `ms` after he appeared or started to leave.
pub fn shown(ms: u64, leaving: Option<u64>) -> f32 {
    let came = (ms as f32 / COME_MS as f32).min(1.0);
    match leaving {
        Some(gone) => came.min(1.0 - (gone as f32 / LEAVE_MS as f32).min(1.0)),
        None => came,
    }
}

/// Where his window's top middle goes: `offset` from `anchor`, where the user
/// dragged him to, kept wholly on the screens (`left, top, right, bottom`).
pub fn placed(anchor: (i32, i32), offset: (i32, i32), (w, h): (u32, u32), screens: (i32, i32, i32, i32)) -> (i32, i32) {
    let half = w as i32 / 2;
    let x = (anchor.0 + offset.0).min(screens.2 - (w as i32 - half)).max(screens.0 + half);
    let y = (anchor.1 + offset.1).min(screens.3 - h as i32).max(screens.1);
    (x, y)
}

/// A `w`×`h` window's pixels with the figure in the middle, its lowest
/// `shown` part at the top: he comes down feet first from under the island.
/// Both are premultiplied BGRA.
pub fn canvas((fw, fh): (u32, u32), figure: &[u8], (w, h): (u32, u32), shown: f32) -> Vec<u8> {
    let mut out = vec![0u8; (w * h * 4) as usize];
    let rows = ((fh.min(h) as f32 * shown.clamp(0.0, 1.0)).round() as u32).min(fh);
    let cols = fw.min(w);
    let (left, from) = ((w - cols) / 2, fh - rows);
    for y in 0..rows {
        let src = ((from + y) * fw * 4) as usize;
        let dst = ((y * w + left) * 4) as usize;
        let n = (cols * 4) as usize;
        out[dst..dst + n].copy_from_slice(&figure[src..src + n]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_things_worth_saying_bring_him() {
        assert_eq!(act_of(&PopupKind::Prayer(crate::prayer::Kind::Morning)), Some(Act::Greet));
        assert_eq!(act_of(&PopupKind::Reminder { what: "a".into(), when: "b".into() }), Some(Act::Greet));
        assert_eq!(act_of(&PopupKind::Timer { minutes: 5 }), Some(Act::Cheer));
        assert_eq!(act_of(&PopupKind::Caps(true)), None);
        assert_eq!(act_of(&PopupKind::Volume { level: 0.5, muted: false }), None);
    }

    #[test]
    fn he_waves_then_talks_then_stands() {
        assert_eq!(pose(Act::Greet, 0), (Move::Wave, 0));
        assert_eq!(pose(Act::Greet, 999), (Move::Wave, 7));
        assert_eq!(pose(Act::Greet, 1125), (Move::Talk, 1));
        assert_eq!(pose(Act::Greet, 3000), (Move::Idle, 0));
        assert_eq!(pose(Act::Cheer, 500), (Move::Celebrate, 4));
        assert_eq!(pose(Act::Cheer, 2000), (Move::Idle, 0));
    }

    #[test]
    fn he_comes_down_and_goes_back_up() {
        assert_eq!(shown(0, None), 0.0);
        assert_eq!(shown(150, None), 0.5);
        assert_eq!(shown(5000, None), 1.0);
        assert_eq!(shown(5000, Some(100)), 0.5);
        assert_eq!(shown(5000, Some(200)), 0.0);
    }

    #[test]
    fn where_he_was_dragged_stays_on_screen() {
        let screen = (0, 0, 1000, 800);
        assert_eq!(placed((500, 40), (0, 0), (100, 200), screen), (500, 40));
        assert_eq!(placed((500, 40), (-100, 300), (100, 200), screen), (400, 340));
        assert_eq!(placed((500, 40), (9000, 9000), (100, 200), screen), (950, 600));
        assert_eq!(placed((500, 40), (-9000, -9000), (100, 200), screen), (50, 0));
    }

    #[test]
    fn his_feet_show_first() {
        // One column, two rows: head (1) above feet (2).
        let figure = [[1u8; 4], [2u8; 4]].concat();
        assert_eq!(canvas((1, 2), &figure, (1, 2), 0.5), [[2u8; 4], [0u8; 4]].concat());
        assert_eq!(canvas((1, 2), &figure, (1, 2), 1.0), figure);
        assert_eq!(canvas((1, 2), &figure, (3, 2), 0.0), vec![0u8; 24]);
    }
}
