//! The Settings window: a normal app window with Windows 11 acrylic glass,
//! a sidebar of pages with coloured icons, and rows of switches, choices
//! and sliders grouped into glass cards. Every change is
//! written straight into config.toml, which the island already watches, so
//! it applies live.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::cell::Cell;
use std::ops::Range;
use std::time::{Duration, Instant};

use windows::Foundation::Numerics::Vector2;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionStretch, SpriteVisual};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::Graphics::Dwm::{
    DWMSBT_MAINWINDOW, DWMWA_CAPTION_COLOR, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DwmExtendFrameIntoClientArea,
    DwmSetWindowAttribute,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, KillTimer, SetTimer, WM_TIMER, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetClientRect,
    GetSystemMetrics, GetWindowLongPtrW, HICON, IDC_ARROW, IMAGE_ICON, IsIconic, LR_DEFAULTCOLOR, LoadCursorW, LoadIconW, LoadImageW, MINMAXINFO,
    SM_CXSMICON, SM_CYSMICON, RegisterClassExW, SW_RESTORE, SW_SHOWNORMAL,
    SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, WM_ACTIVATE, WM_CAPTURECHANGED,
    WM_CHAR, WM_CLOSE, WM_DPICHANGED, WM_GETMINMAXINFO, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY,
    WM_SIZE, WNDCLASSEXW, WS_EX_NOREDIRECTIONBITMAP, WS_OVERLAPPEDWINDOW,
};
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, Result, w};

use super::apps::{self, AppsHit};
use crate::ui::field::Field;
use super::calendars::{self, CalHit, PROVIDERS};
use super::edit::{SaveError, toml_array, toml_string};
use crate::calendar::feeds::{self, Check};
use crate::rafiqi::custom;
use super::model::{CITIES, City, Control, GROUPS, METHODS, MINUTES, Page, Row, cards, named, chosen_language, languages, needs, pages, slider_toml, slider_value, toggle_panel};
use super::widgets::{self, INSET, Look, Pointer, R_CARD, R_CONTROL, WHITE, faint, lit};
use crate::backup;
use crate::config::{self, Config, Rgba, Theme};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::log;
use crate::events::{AppEvent, EventSender};
use crate::monitors;
use crate::prayer::{Kind, Times};
use crate::render::device::RenderDevice;
use crate::update::Status;
use crate::ui::painter::{Align, Painter, TextCache, TextStyle, draw_on};
use crate::ui::touch;

const CLASS: PCWSTR = w!("RafiqiSettings");
const START_W: f32 = 1000.0;
const START_H: f32 = 800.0;
const MIN_W: f32 = 780.0;
const MIN_H: f32 = 520.0;
const SIDEBAR_W: f32 = 236.0;
const PAD: f32 = 32.0;
/// Where the page's title and the line under it sit.
const TITLE_Y: f32 = 26.0;
const SUBTITLE_Y: f32 = 64.0;
/// The colour of what went wrong.
const TROUBLE: Rgba = Rgba(0xFF, 0x8A, 0x8A, 0xFF);
/// Where the page's cards start to show (they scroll under the title).
const TOP: f32 = 104.0;
/// Pages get no wider than this, however wide the window.
const CONTENT_MAX_W: f32 = 1400.0;
/// Between two cards.
const CARD_GAP: f32 = 18.0;
/// The words over a card: the room they add above it.
const HEAD_H: f32 = 32.0;
/// How strong a setting that does nothing now is drawn.
const PALE: f32 = 0.38;
/// Room left under the last card when scrolled to the end.
const BOTTOM_ROOM: f32 = 28.0;
const WHEEL_STEP: f32 = 60.0;
/// The sidebar's pages: where the first is, how far apart, how tall.
const NAV_TOP: f32 = 82.0;
const NAV_STEP: f32 = 32.0;
const NAV_H: f32 = 30.0;
/// A group's caption over its pages.
const NAV_CAPTION: f32 = 28.0;
/// From the window's side to a sidebar line.
const NAV_X: f32 = 8.0;
/// A sidebar line's icon, and the accent bar of the chosen one.
const NAV_ICON: f32 = 16.0;
const NAV_BAR_W: f32 = 3.0;
const NAV_BAR_H: f32 = 16.0;
/// The origin link's gap from the last page, and its heart's colour.
const ORIGIN_GAP: f32 = 8.0;
const ORIGIN_PINK: Rgba = Rgba(0xE0, 0x4F, 0x8A, 0xFF);
/// The island preview at the top of Appearance.
const PREVIEW_H: f32 = 122.0;
/// Windows' message when the pointer leaves the window.
const WM_MOUSELEAVE: u32 = 0x02A3;
/// Set in a mouse message's wparam while the left button is down.
const MK_LBUTTON: usize = 0x0001;

thread_local! {
    /// The open window, so the tray brings it forward instead of opening a second.
    static OPEN: Cell<isize> = const { Cell::new(0) };
}

#[derive(Clone, Debug)]
enum Hit {
    Nav(usize),
    Toggle(&'static str, &'static str, bool),
    Choice(&'static str, &'static str, &'static str),
    Language(&'static str),
    Slider(usize, RectF),
    Panel(&'static str, bool),
    Theme(String),
    Unmute(String),
    /// Keep the clipboard copies of this app again.
    Unskip(String),
    OpenData,
    OpenConfig,
    /// Copy the prompt of a Rafiqi picture; open their folder; back to the built-in one.
    RafiqiPrompt(usize),
    RafiqiFolder,
    RafiqiOriginal,
    AdhanChoose,
    AdhanTry,
    AdhanStop,
    AdhanRemove,
    /// Types into this line.
    Type(&'static str, &'static str),
    /// Calls him down to do this.
    Summon(Kind),
    City(usize),
    Method(u8),
    /// Down to the card of his pictures.
    ToLook,
    VoiceDownload,
    VoiceDelete,
    VoiceAdd,
    VoiceTest,
    VoiceRun(usize),
    VoiceRemove(usize),
    VoiceAgain(usize, usize),
    VoiceEdit(usize, usize),
    VoiceDrop(usize, usize),
    VoiceSave,
    VoiceCancel,
    VoiceAlso(usize),
    /// Shows or hides what can be done to the computer.
    VoiceActions,
    VoiceKind(usize),
    /// A command that does `ACTIONS[0]`.
    VoiceAction(usize),
    VoiceStop,
    VoiceUse(usize),
    VoiceForget(usize),
    VoiceGet(&'static str),
    VoiceBrowse,
    VoiceFile,
    /// Save a backup, choose one, put the chosen one in place, or not.
    Export,
    ChooseBackup,
    Restore,
    ForgetBackup,
    Project,
    Origin,
    CheckUpdate,
    InstallUpdate,
    Cal(CalHit),
    Apps(AppsHit),
}

/// Looks again while a calendar link is being checked.
const TIMER_CHECK: usize = 1;
/// Looks again while the apps on this PC are being read.
const TIMER_APPS: usize = 2;
const CHECK_MS: u32 = 250;
/// Redraws a switch while it slides.
const TIMER_SLIDE: usize = 3;
/// Looks again while Windows' dialog for a backup is up.
const TIMER_BACKUP: usize = 4;
const SLIDE_FRAME_MS: u32 = 15;
/// Looks again while the adhan file is being picked.
const TIMER_ADHAN: usize = 5;
/// Looks again while Whisper downloads or a command is taught.
const TIMER_VOICE: usize = 6;
/// Keeps today's prayers and the adhan's buttons true while their page is open.
const TIMER_PRAYER: usize = 7;
const PRAYER_MS: u32 = 1000;

struct Win {
    hwnd: HWND,
    dev: RenderDevice,
    tx: EventSender,
    _target: DesktopWindowTarget,
    content: SpriteVisual,
    surface: CompositionDrawingSurface,
    text: TextCache,
    view: View,
    hits: Vec<(RectF, Hit)>,
    /// A finger down: where, its last height, and whether it has dragged.
    finger: Option<((f32, f32), f32, bool)>,
    /// Windows will say when the mouse leaves.
    tracking: bool,
    /// A file is being picked for a new spoken command.
    teaching: bool,
    /// A model file is being picked.
    browsing: bool,
    scale: f32,
}

/// What the window shows, and everything needed to draw it.
struct View {
    pages: Vec<Page>,
    page: usize,
    cfg: Config,
    scroll: f32,
    /// The sidebar's own.
    nav_scroll: f32,
    /// What is typed now: its table, its key and the words so far.
    typing: Option<(&'static str, &'static str, Field)>,
    /// Him, for the card at the top of his page, and which of his looks it is.
    figure: Option<custom::Picture>,
    figure_of: Option<custom::Look>,
    /// Today's prayers and Hijri date, once they have come.
    today: Option<(Times, String)>,
    /// Slider being dragged: (row index, track, value shown).
    drag: Option<(usize, RectF, f32)>,
    /// Whose steps "Your calendars" shows.
    provider: usize,
    /// What the last Paste link found wrong.
    apps_said: Option<&'static str>,
    /// The Rafiqi prompt copied last.
    copied: Option<usize>,
    /// Why the last change wasn't saved, until one is.
    unsaved: Option<String>,
    /// The mouse, for what lights up under it.
    ptr: Pointer,
    /// The client area in DIPs.
    size: (f32, f32),
    /// The switch flipped last: its table, key, the side it went to, and when.
    flip: Option<(&'static str, &'static str, bool, Instant)>,
}

/// Opens the Settings window, or brings it forward if it is already open.
pub fn open(dev: &RenderDevice, tx: &EventSender) {
    let open = OPEN.with(|o| o.get());
    if open != 0 {
        let h = HWND(open as *mut _);
        unsafe {
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            raise(h);
        }
        return;
    }
    if let Err(e) = create(dev, tx) {
        log::debug(&format!("settings window failed: {e}"));
    }
}

/// Something it shows has changed elsewhere.
pub fn refresh() {
    if let Some(w) = state(HWND(OPEN.get() as *mut _)) {
        w.redraw();
    }
}

/// The settings themselves mean something else now.
pub fn reread() {
    if let Some(w) = state(HWND(OPEN.get() as *mut _)) {
        w.view.cfg = read_config();
        w.retitle();
        w.redraw();
    }
}

/// Where the window opens: `size`, or what the screen has room for, in the
/// middle of the work area `(left, top, right, bottom)`.
fn first_place((w, h): (i32, i32), area: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    let (aw, ah) = (area.2 - area.0, area.3 - area.1);
    let (w, h) = (w.min(aw), h.min(ah));
    (area.0 + (aw - w) / 2, area.1 + (ah - h) / 2, w, h)
}

fn work_area_of(hwnd: HWND) -> (i32, i32, i32, i32) {
    let all = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let area = monitors::info_for(all).and_then(|m| monitors::work_area(m.rect));
    area.map_or((0, 0, i32::MAX, i32::MAX), |a| (a.left, a.top, a.right, a.bottom))
}

fn create(dev: &RenderDevice, tx: &EventSender) -> Result<()> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            // The app icon (resource 1) on the title bar and taskbar button.
            hIcon: LoadIconW(Some(instance.into()), PCWSTR(1 as _)).unwrap_or_default(),
            hIconSm: LoadImageW(Some(instance.into()), PCWSTR(1 as _), IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_DEFAULTCOLOR)
                .map(|h| HICON(h.0))
                .unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            CLASS,
            &HSTRING::from(tr("Rafiqi Settings")),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            START_W as i32,
            START_H as i32,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
        let (x, y, cw, ch) = first_place(((START_W * scale) as i32, (START_H * scale) as i32), work_area_of(hwnd));
        let _ = SetWindowPos(hwnd, None, x, y, cw, ch, SWP_NOZORDER | SWP_NOACTIVATE);
        glass(hwnd);
        let win = Win::new(hwnd, dev.clone(), tx.clone(), scale)?;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(Box::new(win)) as isize);
        OPEN.with(|o| o.set(hwnd.0 as isize));
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        raise(hwnd);
        if let Some(w) = state(hwnd) {
            w.layout();
        }
    }
    Ok(())
}

/// Brings the window to the front. Windows may refuse focus to a process
/// the user isn't using, so it is also lifted in the z-order directly.
pub fn raise(h: HWND) {
    unsafe {
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        let _ = SetWindowPos(h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        let _ = SetForegroundWindow(h);
    }
}

/// The title bar and its title: Windows' own, so the Mica behind the window
/// runs up through it as in Windows' Settings.
const CAPTION: u32 = 0xFFFF_FFFF;
const CAPTION_TEXT: u32 = 0xFFFF_FFFF;

/// The window's colour where Windows shows no Mica (transparency off).
const SOLID: Rgba = Rgba(0x20, 0x20, 0x20, 0xFF);

/// Dark title bar and Windows 11's Mica behind the whole window.
pub fn glass(hwnd: HWND) {
    unsafe {
        let dark = BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&dark as *const BOOL).cast(), size_of::<BOOL>() as u32);
        // Older Windows 11 builds ignore these and keep the dark title bar.
        for (attr, color) in [(DWMWA_CAPTION_COLOR, CAPTION), (DWMWA_TEXT_COLOR, CAPTION_TEXT)] {
            let _ = DwmSetWindowAttribute(hwnd, attr, (&color as *const u32).cast(), size_of::<u32>() as u32);
        }
        if !crate::winver::is_11() {
            // No Mica: the window paints its own background.
            return;
        }
        let kind = DWMSBT_MAINWINDOW;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &kind as *const _ as *const std::ffi::c_void, size_of_val(&kind) as u32);
        let m = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &m);
    }
}

fn state(hwnd: HWND) -> Option<&'static mut Win> {
    let p = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut Win;
    // SAFETY: set from Box::into_raw in `create`, cleared in WM_NCDESTROY; only
    // this window's procedure (one UI thread) touches it.
    unsafe { p.as_mut() }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCDESTROY {
        let p = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) } as *mut Win;
        if !p.is_null() {
            drop(unsafe { Box::from_raw(p) });
        }
        OPEN.with(|o| o.set(0));
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    if msg == WM_GETMINMAXINFO {
        let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
        let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
        info.ptMinTrackSize.x = (MIN_W * scale) as i32;
        info.ptMinTrackSize.y = (MIN_H * scale) as i32;
        return LRESULT(0);
    }
    match state(hwnd) {
        Some(w) => w.handle(msg, wparam, lparam).unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }),
        None => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

impl Win {
    fn new(hwnd: HWND, dev: RenderDevice, tx: EventSender, scale: f32) -> Result<Win> {
        // What an earlier window was told is no news; a dialog still up is.
        backup::forget();
        if backup::state() == backup::State::Choosing {
            unsafe {
                SetTimer(Some(hwnd), TIMER_BACKUP, CHECK_MS, None);
            }
        }
        let c = &dev.compositor;
        let interop: ICompositorDesktopInterop = c.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        let root = c.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
        target.SetRoot(&root)?;
        let content = c.CreateSpriteVisual()?;
        root.Children()?.InsertAtTop(&content)?;
        let surface = dev.create_surface(1.0, 1.0)?;
        Ok(Win {
            hwnd,
            dev,
            tx,
            _target: target,
            content,
            surface,
            text: TextCache::default(),
            view: View { pages: pages(), page: 0, cfg: read_config(), scroll: 0.0, nav_scroll: 0.0, typing: None, figure: None, figure_of: None, today: None, drag: None, provider: 0, apps_said: None, copied: None, unsaved: None, ptr: Pointer::default(), size: (0.0, 0.0), flip: None },
            hits: Vec::new(),
            finger: None,
            tracking: false, teaching: false, browsing: false,
            scale,
        })
    }

    fn handle(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_SIZE => self.layout(),
            WM_DPICHANGED => {
                self.scale = (wparam.0 & 0xFFFF) as f32 / 96.0;
                let r = unsafe { &*(lparam.0 as *const RECT) };
                unsafe {
                    let _ = SetWindowPos(self.hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                }
                self.layout();
            }
            WM_ACTIVATE => {
                // Pick up edits made in the file or the island meanwhile.
                self.view.cfg = read_config();
                // Back from the folder with new pictures of Rafiqi, perhaps.
                crate::rafiqi::desktop::look_again(false);
                if wparam.0 & 0xFFFF == 0 {
                    self.keep_typed();
                }
                self.arrive();
                self.redraw();
                return None;
            }
            WM_CHAR if self.view.typing.is_some() => {
                match char::from_u32(wparam.0 as u32) {
                    Some('\r') => self.keep_typed(),
                    Some('\u{1b}') => self.view.typing = None,
                    // Ctrl+V.
                    Some('\u{16}') => {
                        let text = crate::clipboard::watch::read_text(self.hwnd).unwrap_or_default();
                        if let Some((.., field)) = self.view.typing.as_mut() {
                            field.paste(&text);
                        }
                    }
                    Some(ch) => {
                        if let Some((.., field)) = self.view.typing.as_mut() {
                            field.type_char(ch);
                        }
                    }
                    None => {}
                }
                self.redraw();
            }
            WM_CHAR if editing().is_some() => {
                let typed = char::from_u32(wparam.0 as u32);
                match typed {
                    Some('\r') => {
                        if let Some((i, n, field)) = editing().take() {
                            crate::voice::rewrite(i, n, &field.text);
                        }
                    }
                    Some('\u{1b}') => {
                        editing().take();
                    }
                    Some(ch) => {
                        if let Some((.., field)) = editing().as_mut() {
                            field.type_char(ch);
                        }
                    }
                    None => {}
                }
                self.redraw();
            }
            WM_LBUTTONDOWN => {
                let at = self.dip(lparam);
                // A finger lost on the way never lifted: start afresh.
                self.finger = None;
                self.view.ptr = Pointer { at: Some(at), down: true };
                // A finger may be scrolling: its tap counts when it lifts.
                if touch::from_finger() && !matches!(self.hit_at(at), Some(Hit::Slider(..))) {
                    self.finger = Some((at, at.1, false));
                    unsafe {
                        SetCapture(self.hwnd);
                    }
                    self.redraw();
                } else {
                    self.on_down(at);
                }
            }
            WM_MOUSEMOVE if self.finger.is_some() => {
                let (x, y) = self.dip(lparam);
                if let Some(((sx, sy), last, moved)) = self.finger.as_mut() {
                    *moved = *moved || touch::is_drag(x - *sx, y - *sy);
                    if *moved {
                        // The page follows the finger, and nothing stays pressed.
                        if *sx < SIDEBAR_W { self.view.nav_scroll -= y - *last } else { self.view.scroll -= y - *last }
                        *last = y;
                        self.view.ptr = Pointer::default();
                        self.redraw();
                    }
                }
            }
            WM_LBUTTONUP if self.finger.is_some() => {
                // Taken first: letting go of the mouse sends WM_CAPTURECHANGED
                // straight away, and that clears it.
                let finger = self.finger.take();
                unsafe {
                    let _ = ReleaseCapture();
                }
                self.view.ptr = Pointer::default();
                match finger {
                    Some((at, _, false)) => self.on_down(at),
                    _ => self.redraw(),
                }
            }
            // Taken away (Alt+Tab, a dialog): no button-up follows.
            WM_CAPTURECHANGED => {
                self.finger = None;
                if self.view.drag.is_some() {
                    self.on_drag_end();
                }
            }
            WM_MOUSEMOVE if self.view.drag.is_some() => self.on_drag(self.dip(lparam).0),
            WM_LBUTTONUP if self.view.drag.is_some() => self.on_drag_end(),
            WM_MOUSEMOVE => self.on_hover(self.dip(lparam), wparam.0 & MK_LBUTTON != 0),
            WM_LBUTTONUP => {
                if self.view.ptr.down {
                    self.view.ptr.down = false;
                    self.redraw();
                }
            }
            WM_MOUSELEAVE => self.on_leave(),
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as f32;
                let by = delta / 120.0 * WHEEL_STEP;
                if self.view.ptr.at.is_some_and(|(x, _)| x < SIDEBAR_W) { self.view.nav_scroll -= by } else { self.view.scroll -= by }
                self.redraw();
            }
            WM_TIMER if wparam.0 == TIMER_APPS => {
                if !apps::looking() {
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), TIMER_APPS);
                    }
                }
                self.redraw();
            }
            WM_TIMER if wparam.0 == TIMER_SLIDE => {
                let done = self.view.flip.is_none_or(|(.., at)| at.elapsed() >= Duration::from_millis(widgets::SWITCH_MS));
                if done {
                    self.view.flip = None;
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), TIMER_SLIDE);
                    }
                }
                self.redraw();
            }
            WM_TIMER if wparam.0 == TIMER_CHECK => {
                if feeds::check() != Check::Checking {
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), TIMER_CHECK);
                    }
                }
                self.redraw();
            }
            WM_TIMER if wparam.0 == TIMER_BACKUP => {
                if backup::state() != backup::State::Choosing {
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), TIMER_BACKUP);
                    }
                }
                self.redraw();
            }
            WM_TIMER if wparam.0 == TIMER_VOICE => {
                let mut picking = false;
                if self.teaching {
                    let (up, chosen) = crate::prayer::sound::chosen();
                    picking = up;
                    if let Some(path) = chosen {
                        crate::voice::learn(&self.view.cfg.voice, crate::voice::Teach::New(path));
                    }
                    self.teaching = up;
                }
                if self.browsing {
                    let (up, chosen) = crate::prayer::sound::chosen();
                    picking = up;
                    if let Some(path) = chosen {
                        if crate::voice::engine::add(&path) {
                            self.write("voice", "model", &toml_string(&path));
                        }
                    }
                    self.browsing = up;
                }
                if !picking && !crate::voice::busy() && crate::voice::engine::progress() >= crate::voice::engine::IDLE {
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), TIMER_VOICE);
                    }
                }
                self.redraw();
            }
            WM_TIMER if wparam.0 == TIMER_PRAYER => {
                if self.view.shows(|c| matches!(c, Control::PrayerToday)) {
                    self.view.today = crate::prayer::today(&self.view.cfg.prayer);
                } else {
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), TIMER_PRAYER);
                    }
                }
                self.redraw();
            }
            WM_TIMER if wparam.0 == TIMER_ADHAN => {
                let (up, chosen) = crate::prayer::sound::chosen();
                if let Some(path) = chosen {
                    self.write("prayer", "adhan_sound", &toml_string(&path));
                }
                if !up {
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), TIMER_ADHAN);
                    }
                }
                self.redraw();
            }
            WM_CLOSE => unsafe {
                let _ = DestroyWindow(self.hwnd);
            },
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn dip(&self, lparam: LPARAM) -> (f32, f32) {
        let x = (lparam.0 & 0xFFFF) as i16 as f32 / self.scale;
        let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / self.scale;
        // Drawn as in a mirror in Arabic, and pressed the same way.
        (self.view.mirror().map_or(x, |w| w - x), y)
    }

    /// The mouse moved: redraws only when it is over something else now.
    fn on_hover(&mut self, at: (f32, f32), down: bool) {
        if touch::from_finger() {
            return;
        }
        self.track_leave();
        let was = (under(&self.hits, self.view.ptr.at), self.view.ptr.down);
        self.view.ptr = Pointer { at: Some(at), down };
        if (under(&self.hits, self.view.ptr.at), down) != was {
            self.redraw();
        }
    }

    fn on_leave(&mut self) {
        self.tracking = false;
        let was = under(&self.hits, self.view.ptr.at);
        self.view.ptr = Pointer::default();
        if was.is_some() {
            self.redraw();
        }
    }

    /// Asks Windows for WM_MOUSELEAVE, once each time the mouse comes in.
    fn track_leave(&mut self) {
        if self.tracking {
            return;
        }
        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
        self.tracking = unsafe { TrackMouseEvent(&mut t).is_ok() };
    }

    /// Matches the drawing surface to the client area and redraws.
    fn layout(&mut self) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut r);
        }
        let (pw, ph) = ((r.right - r.left).max(1) as f32, (r.bottom - r.top).max(1) as f32);
        if (pw, ph) != (self.view.size.0 * self.scale, self.view.size.1 * self.scale) || self.view.size.0 == 0.0 {
            if let Err(e) = self.resize(pw, ph) {
                log::debug(&format!("settings resize failed: {e}"));
                return;
            }
            self.view.size = (pw / self.scale, ph / self.scale);
        }
        self.redraw();
    }

    fn resize(&mut self, pw: f32, ph: f32) -> Result<()> {
        self.surface = self.dev.create_surface(pw, ph)?;
        let brush = self.dev.compositor.CreateSurfaceBrushWithSurface(&self.surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        self.content.SetBrush(&brush)?;
        self.content.SetSize(Vector2 { x: pw, y: ph })
    }

    /// Slides the switch for `table`.`key` over to `on`.
    fn start_slide(&mut self, table: &'static str, key: &'static str, on: bool) {
        self.view.flip = Some((table, key, on, Instant::now()));
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_SLIDE, SLIDE_FRAME_MS, None);
        }
    }

    fn redraw(&mut self) {
        let accent = self.view.cfg.active_theme().accent;
        let theme = Theme { text: WHITE, subtext: faint(0x9E), accent: Rgba(accent.0, accent.1, accent.2, 0xFF), ..Theme::default() };
        let mut hits = Vec::new();
        let surface = self.surface.clone();
        let dwrite = self.dev.dwrite.clone();
        self.view.clamp_scroll();
        let blur = crate::render::blur_behind();
        let view = &self.view;
        let res = draw_on(&surface, &dwrite, &self.text, &theme, self.scale, |p| view.draw(p, !blur, &mut hits));
        if let Err(e) = res {
            log::debug(&format!("settings draw failed: {e}"));
        }
        self.hits = hits;
    }

    /// What is under (`x`, `y`): the topmost hit.
    fn hit_at(&self, (x, y): (f32, f32)) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h).map(|(_, h)| h.clone())
    }

    /// Listens for a command's words.
    fn teach(&mut self, teach: crate::voice::Teach) {
        if !crate::voice::engine::ready(&self.view.cfg.voice.model) {
            return;
        }
        crate::voice::learn(&self.view.cfg.voice, teach);
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_VOICE, CHECK_MS, None);
        }
    }

    /// Writes what was typed into the file, if it is something else now.
    fn keep_typed(&mut self) {
        let Some((table, key, field)) = self.view.typing.take() else { return };
        let was = self.view.typed_text(table, key).unwrap_or_default();
        if field.text.trim() != was {
            self.write(table, key, &toml_string(field.text.trim()));
        }
    }

    /// Fetches what the page that is shown needs.
    fn arrive(&mut self) {
        if self.view.shows(|c| matches!(c, Control::Hero)) {
            let look = custom::look();
            if self.view.figure_of != Some(look) {
                self.view.figure = custom::portrait(FIGURE_PX);
                self.view.figure_of = Some(look);
            }
        }
        if self.view.shows(|c| matches!(c, Control::PrayerToday)) {
            self.view.today = crate::prayer::today(&self.view.cfg.prayer);
            unsafe {
                SetTimer(Some(self.hwnd), TIMER_PRAYER, PRAYER_MS, None);
            }
        }
    }

    fn on_down(&mut self, (x, y): (f32, f32)) {
        let hit = self.hit_at((x, y));
        // Pressing anywhere else is as good as Enter.
        let same = matches!((&hit, &self.view.typing), (Some(Hit::Type(t, k)), Some((tt, tk, _))) if t == tt && k == tk);
        if !same && self.view.typing.is_some() {
            self.keep_typed();
            self.redraw();
        }
        let Some(hit) = hit else {
            return;
        };
        match hit {
            Hit::Nav(i) => {
                self.view.page = i;
                self.view.scroll = 0.0;
                self.view.apps_said = None;
                self.view.copied = None;
                self.arrive();
                if self.view.pages[i].rows.iter().any(|r| matches!(r.control, Control::AiAdd)) {
                    // What was installed since is found too.
                    apps::look_again();
                    unsafe {
                        SetTimer(Some(self.hwnd), TIMER_APPS, CHECK_MS, None);
                    }
                }
            }
            Hit::Toggle(t, k, on) => {
                self.start_slide(t, k, on);
                let value = on.to_string();
                match needs(t, k, on) {
                    Some(other) => self.write_all(t, &[(k, &value), (other, "true")]),
                    None => self.write(t, k, &value),
                }
            }
            Hit::Choice(t, k, v) => self.write(t, k, &toml_string(v)),
            Hit::Panel(name, on) => {
                let list = toggle_panel(&self.view.cfg.panels, name, on);
                if list.is_empty() {
                    // At least one tab stays.
                    self.redraw();
                    return;
                }
                self.start_slide("panels", name, on);
                self.write_all("", &[("panels", &toml_array(&list)), ("panels_version", &config::PANELS_VERSION.to_string())]);
            }
            Hit::Theme(name) => self.write("", "theme", &toml_string(&name)),
            Hit::Language(code) => self.write("general", "language", &toml_string(code)),
            Hit::Unmute(app) => {
                let list: Vec<String> = self.view.cfg.notifications.muted_apps.iter().filter(|a| **a != app).cloned().collect();
                self.write("notifications", "muted_apps", &toml_array(&list));
            }
            Hit::Unskip(app) => {
                let list: Vec<String> = self.view.cfg.clipboard.skip_apps.iter().filter(|a| **a != app).cloned().collect();
                self.write("clipboard", "skip_apps", &toml_array(&list));
            }
            Hit::OpenData => shell_open(&config::data_dir().to_string_lossy()),
            Hit::OpenConfig => shell_open(&config::config_path().to_string_lossy()),
            Hit::RafiqiPrompt(i) => {
                use crate::clipboard::watch::{Payload, write};
                if let Some((.., prompt)) = custom::POSES.get(i)
                    && write(self.hwnd, Payload::Text(prompt)).is_ok()
                {
                    self.view.copied = Some(i);
                }
            }
            Hit::RafiqiFolder => {
                let _ = std::fs::create_dir_all(custom::dir());
                shell_open(&custom::dir().to_string_lossy());
            }
            Hit::RafiqiOriginal => {
                custom::put_aside();
                crate::rafiqi::desktop::look_again(false);
                self.arrive();
            }
            Hit::Type(table, key) => {
                if !same {
                    let mut field = Field::typing(self.hwnd, self.view.typed_text(table, key).unwrap_or_default());
                    // All of it chosen: a new word takes its place.
                    field.type_char('\u{1}');
                    self.view.typing = Some((table, key, field));
                }
            }
            Hit::Summon(kind) => {
                // He comes under the closed island, so it closes first.
                self.tx.send(AppEvent::CloseIsland);
                self.tx.send(AppEvent::Summon(kind));
            }
            Hit::City(i) => {
                if let Some(City(city, _, country, method)) = CITIES.get(i) {
                    self.write_all("prayer", &[("city", &toml_string(city)), ("country", &toml_string(country)), ("method", &method.to_string())]);
                    self.arrive();
                }
            }
            Hit::Method(n) => {
                self.write("prayer", "method", &n.to_string());
                self.arrive();
            }
            Hit::ToLook => {
                self.view.scroll = f32::MAX;
            }
            Hit::VoiceDownload => {
                crate::voice::engine::download(self.view.cfg.voice.model.clone());
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_VOICE, CHECK_MS, None);
                }
            }
            Hit::VoiceDelete => crate::voice::engine::delete(&self.view.cfg.voice.model),
            Hit::VoiceAdd => {
                self.teaching = true;
                crate::prayer::sound::choose_any();
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_VOICE, CHECK_MS, None);
                }
            }
            Hit::VoiceTest => {
                if crate::voice::engine::ready(&self.view.cfg.voice.model) {
                    crate::voice::try_it(&self.view.cfg.voice);
                    unsafe {
                        SetTimer(Some(self.hwnd), TIMER_VOICE, CHECK_MS, None);
                    }
                }
            }
            Hit::VoiceRun(i) => {
                for target in crate::voice::commands().get(i).map_or(&[][..], |c| &c.run) {
                    if crate::voice::act::run(target) {
                        continue;
                    }
                    match target.strip_prefix("play:") {
                        Some(sound) => crate::prayer::play(sound, self.view.cfg.prayer.adhan_volume),
                        None => shell_open(target),
                    }
                }
            }
            Hit::VoiceRemove(i) => {
                editing().take();
                crate::voice::remove(i);
            }
            Hit::VoiceUse(i) => {
                if let Some((name, _)) = crate::voice::engine::models().get(i) {
                    self.write("voice", "model", &toml_string(name));
                }
            }
            Hit::VoiceForget(i) => {
                if let Some((name, _)) = crate::voice::engine::models().get(i) {
                    crate::voice::engine::delete(name);
                }
            }
            Hit::VoiceGet(name) => {
                crate::voice::engine::download(name.to_string());
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_VOICE, CHECK_MS, None);
                }
            }
            Hit::VoiceBrowse => {
                self.browsing = true;
                crate::prayer::sound::choose_any();
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_VOICE, CHECK_MS, None);
                }
            }
            Hit::VoiceAgain(i, n) => self.teach(crate::voice::Teach::Phrase(i, n)),
            Hit::VoiceEdit(i, n) => {
                if let Some(words) = crate::voice::commands().get(i).and_then(|c| c.say.get(n)) {
                    let mut field = Field::default();
                    field.text = words.clone();
                    *editing() = Some((i, n, field));
                }
            }
            Hit::VoiceDrop(i, n) => {
                editing().take();
                crate::voice::forget_phrase(i, n);
            }
            Hit::VoiceSave => {
                if let Some((i, n, field)) = editing().take() {
                    crate::voice::rewrite(i, n, &field.text);
                }
            }
            Hit::VoiceCancel => {
                editing().take();
            }
            Hit::VoiceAlso(i) => self.teach(crate::voice::Teach::Also(i)),
            Hit::VoiceActions => {
                ACTIONS_SHOWN.fetch_not(Ordering::Relaxed);
            }
            Hit::VoiceKind(i) => ACTION_KIND.store(i, Ordering::Relaxed),
            Hit::VoiceAction(i) => {
                if let Some(a) = crate::voice::act::ACTIONS.get(i) {
                    ACTIONS_SHOWN.store(false, Ordering::Relaxed);
                    self.teach(crate::voice::Teach::New(format!("do:{}", a.id)));
                }
            }
            // Listening again while listening ends it.
            Hit::VoiceStop => self.teach(crate::voice::Teach::Also(usize::MAX)),
            Hit::VoiceFile => {
                let file = crate::voice::commands_file();
                if !file.exists() {
                    let say = if crate::i18n::from_the_right() { "افتح شغلي" } else { "open my work" };
                    let sample = format!("[\n  {{\n    \"say\": [\"{say}\"],\n    \"run\": [\"notepad.exe\", \"https://www.google.com\"]\n  }}\n]\n");
                    let _ = std::fs::write(&file, sample);
                }
                let what = file.display();
                unsafe {
                    ShellExecuteW(None, w!("open"), w!("notepad.exe"), &HSTRING::from(format!("\"{what}\"")), None, SW_SHOWNORMAL);
                }
            }
            Hit::AdhanChoose => {
                crate::prayer::sound::choose();
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_ADHAN, CHECK_MS, None);
                }
            }
            Hit::AdhanTry => crate::prayer::play(&self.view.cfg.prayer.adhan_sound, self.view.cfg.prayer.adhan_volume),
            Hit::AdhanStop => crate::prayer::stop(),
            Hit::AdhanRemove => {
                crate::prayer::stop();
                self.write("prayer", "adhan_sound", &toml_string(""));
            }
            Hit::Export | Hit::ChooseBackup => {
                if matches!(hit, Hit::Export) { backup::export() } else { backup::choose() }
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_BACKUP, CHECK_MS, None);
                }
            }
            Hit::Restore => {
                if backup::restore() {
                    crate::update::ask_restart();
                }
            }
            Hit::ForgetBackup => backup::forget(),
            Hit::Project => shell_open(crate::update::PAGE),
            Hit::Origin => shell_open(crate::update::ORIGIN),
            Hit::CheckUpdate => crate::update::check_now(),
            Hit::InstallUpdate => crate::update::ask_install(),
            Hit::Slider(i, track) => {
                unsafe {
                    SetCapture(self.hwnd);
                }
                self.view.drag = Some((i, track, 0.0));
                self.on_drag(x);
                return;
            }
            Hit::Cal(h) => self.on_calendar(h),
            Hit::Apps(h) => self.on_apps(h),
        }
        self.redraw();
    }

    fn on_apps(&mut self, h: AppsHit) {
        let cfg = &self.view.cfg;
        let add = |w: &mut Self, new: config::AiApp| match apps::apps_after_adding(&w.view.cfg, new) {
            Some(list) => {
                w.write("ai", "apps", &crate::ai::apps_toml(&list));
                w.view.apps_said = None;
            }
            None => w.view.apps_said = Some(k!("It is in the AI tab already.")),
        };
        match h {
            AppsHit::Show(id, show) => {
                if let Some(list) = apps::hidden_after(cfg, id, show) {
                    self.write("ai", "hidden", &toml_array(&list));
                }
            }
            AppsHit::Remove(i) => {
                let list: Vec<config::AiApp> = cfg.ai.apps.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, a)| a.clone()).collect();
                self.write("ai", "apps", &crate::ai::apps_toml(&list));
            }
            AppsHit::Add(new) => add(self, new),
            AppsHit::Paste => {
                // Only on a press: the clipboard is read once and not kept.
                let text = crate::clipboard::watch::read_text(self.hwnd).unwrap_or_default();
                match crate::ai::from_paste(&text) {
                    Some(new) => add(self, new),
                    None => self.view.apps_said = Some(k!("The clipboard has no link or program path.")),
                }
            }
            AppsHit::Player(id) => self.write("music", "player", &toml_string(&id)),
        }
    }

    fn on_calendar(&mut self, h: CalHit) {
        match h {
            CalHit::Provider(i) => self.view.provider = i,
            CalHit::Open(i) => shell_open(PROVIDERS[i.min(PROVIDERS.len() - 1)].page),
            CalHit::Paste => {
                // Only on a press: the clipboard is read once and not kept.
                let text = crate::clipboard::watch::read_text(self.hwnd).unwrap_or_default();
                feeds::add(&text);
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_CHECK, CHECK_MS, None);
                }
            }
            CalHit::Remove(i) => feeds::remove(i),
        }
    }

    fn on_drag(&mut self, x: f32) {
        let Some((i, track, _)) = self.view.drag else { return };
        let Some((_, _, min, max, step)) = self.view.slider_of(i) else { return };
        let v = slider_value((x - track.x) / track.w, min, max, step);
        self.view.drag = Some((i, track, v));
        self.redraw();
    }

    fn on_drag_end(&mut self) {
        // Taken before letting go, which runs WM_CAPTURECHANGED at once.
        let drag = self.view.drag.take();
        unsafe {
            let _ = ReleaseCapture();
        }
        // A finger leaves nothing under it to light up.
        self.view.ptr = if touch::from_finger() { Pointer::default() } else { Pointer { down: false, ..self.view.ptr } };
        let Some((i, _, v)) = drag else { return };
        if let Some((t, k, _, _, step)) = self.view.slider_of(i) {
            self.write(t, k, &slider_toml(v, step));
        }
        self.redraw();
    }

    /// Sets one key in config.toml (the island reloads it by itself).
    fn write(&mut self, table: &str, key: &str, value: &str) {
        self.write_all(table, &[(key, value)]);
    }

    /// The title bar, in the current language.
    fn retitle(&self) {
        unsafe {
            let _ = SetWindowTextW(self.hwnd, &HSTRING::from(tr("Rafiqi Settings")));
        }
    }

    fn write_all(&mut self, table: &str, keys: &[(&str, &str)]) {
        match super::edit::save_keys(table, keys) {
            Ok(c) => {
                // The words change at once; the island follows when it reads the file.
                if crate::i18n::apply(&c.general.language) {
                    self.retitle();
                }
                self.view.cfg = c;
                self.view.unsaved = None;
            }
            Err(e) => {
                log::debug(&format!("settings: {e}"));
                self.view.unsaved = Some(why_unsaved(&e));
            }
        }
    }
}

impl View {
    /// The whole window; `backdrop` when Windows paints no glass behind it.
    fn draw(&self, p: &mut Painter, backdrop: bool, hits: &mut Vec<(RectF, Hit)>) {
        let (w, h) = self.size;
        p.set_mirror(self.mirror());
        if backdrop {
            p.round_rect(RectF { x: 0.0, y: 0.0, w, h }, 0.0, SOLID);
        }
        self.draw_sidebar(p, h, hits);
        self.draw_page(p, RectF { x: SIDEBAR_W, y: 0.0, w: w - SIDEBAR_W, h }, hits);
    }

    /// The width everything is mirrored in, in a language read from the right.
    fn mirror(&self) -> Option<f32> {
        crate::i18n::from_the_right().then_some(self.size.0)
    }

    /// Whether the page that is open has such a control.
    fn shows(&self, what: fn(&Control) -> bool) -> bool {
        self.pages[self.page].rows.iter().any(|r| what(&r.control))
    }

    /// What is set for a line that is typed.
    fn typed_text(&self, table: &str, key: &str) -> Option<&str> {
        self.pages.iter().flat_map(|p| &p.rows).find_map(|r| match r.control {
            Control::Text { table: t, key: k, get, .. } if t == table && k == key => Some(get(&self.cfg)),
            _ => None,
        })
    }

    fn draw_sidebar(&self, p: &mut Painter, h: f32, hits: &mut Vec<(RectF, Hit)>) {
        draw_brand(p);
        let spots = nav_spots();
        let view = RectF { x: 0.0, y: NAV_TOP - 4.0, w: SIDEBAR_W, h: h - NAV_TOP + 4.0 };
        let shows = |r: &RectF| r.y + r.h > view.y && r.y < h;
        p.push_clip(view);
        for (caption, y) in &spots.captions {
            let st = TextStyle { size: 12.0, weight: 600, color: faint(0x80), ..TextStyle::default() };
            p.text(tr(caption), RectF { x: NAV_X + 14.0, y: y - self.nav_scroll + 6.0, w: SIDEBAR_W - 40.0, h: 18.0 }, &st);
        }
        for (i, (page, y)) in self.pages.iter().zip(&spots.pages).enumerate() {
            let r = nav_line(y - self.nav_scroll);
            if shows(&r) {
                self.draw_nav(p, r, page, i == self.page);
                hits.push((r, Hit::Nav(i)));
            }
        }
        let r = nav_line(spots.origin - self.nav_scroll);
        if shows(&r) {
            self.draw_origin(p, r);
            hits.push((r, Hit::Origin));
        }
        thumb(p, SIDEBAR_W - 5.0, view, self.nav_scroll, spots.end - NAV_TOP);
        p.pop_clip();
    }

    /// The sidebar's link to the project this one is built on, lit on hover.
    fn draw_origin(&self, p: &mut Painter, r: RectF) {
        nav_item(p, r, self.ptr.look(r), false, ORIGIN_PINK, '\u{EB52}', tr("Based on PixelPerch"));
    }

    /// One page in the sidebar: its icon in its colour and its name, on a
    /// lighter layer with the accent's bar beside it when chosen.
    fn draw_nav(&self, p: &mut Painter, r: RectF, page: &Page, on: bool) {
        nav_item(p, r, self.ptr.look(r), on, page.colour, page.glyph, tr(page.title));
    }

    fn row_height(&self, r: &Row) -> f32 {
        row_height(r, self.content_w(), &self.cfg)
    }

    /// How wide the page's cards are.
    fn content_w(&self) -> f32 {
        (self.size.0 - SIDEBAR_W - 2.0 * PAD).min(CONTENT_MAX_W)
    }

    /// The preview's height and the gap under it, on the page that has one
    /// (the one with the themes).
    fn preview_room(page: &Page) -> f32 {
        if page.rows.iter().any(|r| matches!(r.control, Control::Themes)) { PREVIEW_H + CARD_GAP } else { 0.0 }
    }

    /// How tall each row of the page is.
    fn row_heights(&self) -> Vec<f32> {
        self.pages[self.page].rows.iter().map(|r| self.row_height(r)).collect()
    }

    /// Keeps the page's scroll within its content.
    fn clamp_scroll(&mut self) {
        let view_h = self.size.1 - TOP;
        self.scroll = self.scroll.clamp(0.0, (self.content_h() - view_h).max(0.0));
        self.nav_scroll = self.nav_scroll.clamp(0.0, (nav_spots().end - self.size.1).max(0.0));
    }

    /// How tall the page is, with the room under it.
    fn content_h(&self) -> f32 {
        let page = &self.pages[self.page];
        let (_, rows) = stack(&self.row_heights(), &cards(&page.rows), &heads(&page.rows));
        Self::preview_room(page) + rows + BOTTOM_ROOM
    }

    fn draw_page(&self, p: &mut Painter, area: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let page = &self.pages[self.page];
        let (x, w) = (area.x + PAD, self.content_w());
        draw_head(p, page, self.unsaved.as_deref(), x, w);
        let view = RectF { x: area.x, y: TOP, w: area.w, h: area.h - TOP };
        if self.scroll > 0.0 {
            // A fine line where the cards slide under the title.
            widgets::hairline(p, area.x, TOP - 1.0, area.w);
        }
        p.push_clip(view);
        let mut y = TOP - self.scroll;
        if Self::preview_room(page) > 0.0 {
            self.draw_preview(p, RectF { x, y, w, h: PREVIEW_H });
            y += Self::preview_room(page);
        }
        let heights = self.row_heights();
        let groups = cards(&page.rows);
        let (ys, _) = stack(&heights, &groups, &heads(&page.rows));
        let shows = |r: RectF| r.y + r.h > view.y && r.y < view.y + view.h;
        for g in groups {
            let last = g.end - 1;
            let head = page.rows[g.start].head;
            if !head.is_empty() {
                let st = TextStyle { size: 14.0, weight: 600, color: WHITE, ..TextStyle::default() };
                p.text(tr(head), RectF { x: x + 2.0, y: y + ys[g.start] - HEAD_H + 4.0, w, h: 20.0 }, &st);
            }
            for i in g.clone() {
                let r = RectF { x, y: y + ys[i], w, h: heights[i] };
                if !shows(r) {
                    continue;
                }
                // Each setting on a card of its own, a little apart.
                let c = row_card(r, i == g.start, i == last);
                widgets::card(p, c);
                let row = &page.rows[i];
                let works = row.works(&self.cfg);
                if works && row.control.flips() {
                    widgets::card_lit(p, c, self.ptr.look(r));
                }
                let before = hits.len();
                p.set_strength(if works { 1.0 } else { PALE });
                self.draw_row(p, r, i, row, if works { self.ptr } else { Pointer::default() }, hits);
                p.set_strength(1.0);
                if !works {
                    hits.truncate(before);
                }
            }
        }
        thumb(p, area.x + area.w - 5.0, view, self.scroll, self.content_h());
        p.pop_clip();
        hits.retain(|(r, h)| matches!(h, Hit::Nav(_) | Hit::Origin) || shows(*r));
    }

    /// The island as it will look: closed and open, in the current theme.
    fn draw_preview(&self, p: &mut Painter, r: RectF) {
        widgets::card(p, r);
        let theme = self.cfg.active_theme();
        let isl = &self.cfg.island;
        let fill = Rgba(theme.tint.0, theme.tint.1, theme.tint.2, theme.tint.3.max(0xC0));
        let cw = isl.collapsed_w.min(r.w / 2.0 - 40.0);
        let closed = RectF { x: r.x + r.w * 0.25 - cw / 2.0, y: r.y + r.h / 2.0 - isl.collapsed_h / 2.0, w: cw, h: isl.collapsed_h };
        p.round_rect(closed, isl.radius_collapsed.min(closed.h / 2.0), fill);
        p.circle(closed.x + closed.w - 18.0, closed.y + closed.h / 2.0, 3.5, theme.accent);
        let k = (r.h - 24.0) / isl.expanded_h;
        let open = RectF { w: isl.expanded_w * k, h: isl.expanded_h * k, x: r.x + r.w * 0.72 - isl.expanded_w * k / 2.0, y: r.y + 12.0 };
        p.round_rect(open, isl.radius_expanded * k, fill);
        let st = TextStyle { size: 11.0, align: Align::Center, ..TextStyle::default() };
        p.text(&format!("{} · {} · {}", tr("Music"), tr("Tasks"), tr("Clipboard")), RectF { y: open.y + 8.0, h: 16.0, ..open }, &TextStyle { color: theme.text, ..st });
        p.progress(RectF { x: open.x + 16.0, y: open.y + open.h - 22.0, w: open.w - 32.0, h: 4.0 }, 0.4, theme.accent);
    }

    /// How wide a row's control is, so its words stop short of it.
    fn control_w(&self, p: &Painter, row: &Row) -> f32 {
        match &row.control {
            Control::Toggle { .. } | Control::Panel(_) => {
                let st = TextStyle { size: 14.0, ..TextStyle::default() };
                let words = p.text_width(tr("On"), &st).max(p.text_width(tr("Off"), &st)).ceil();
                widgets::SWITCH_W + widgets::SWITCH_WORDS_GAP + words
            }
            Control::Choice { options, .. } => widgets::segments_width(p, &labels(options)),
            Control::Slider { .. } => SLIDER_W + VALUE_W,
            Control::Text { .. } => LINE_W,
            Control::Try(what) => what.iter().map(|(label, _)| widgets::button_width(p, tr(label)) + 10.0).sum::<f32>() - 10.0,
            _ => 0.0,
        }
    }

    /// How far on the switch for `table`.`key` is drawn, from 0 to 1: `on`,
    /// unless it was just flipped there and is still sliding.
    fn slid(&self, table: &str, key: &str, on: bool) -> f32 {
        let settled = if on { 1.0 } else { 0.0 };
        match self.flip {
            Some((t, k, to, at)) if t == table && k == key && to == on => {
                let s = widgets::slide(at.elapsed().as_millis() as u64);
                if on { s } else { 1.0 - s }
            }
            _ => settled,
        }
    }

    fn draw_row(&self, p: &mut Painter, r: RectF, i: usize, row: &Row, ptr: Pointer, hits: &mut Vec<(RectF, Hit)>) {
        // A switch's whole card is pressed to flip it, so the whole card lights up.
        let look = if row.control.flips() { ptr.look(r) } else { Look::Idle };
        if !matches!(row.control, Control::Hero) {
            self.draw_label(p, r, row);
        }
        let cy = r.y + r.h / 2.0;
        let right = r.x + r.w - INSET;
        match &row.control {
            Control::Toggle { table, key, get } => {
                let on = get(&self.cfg);
                widgets::switch_at(p, right, cy, self.slid(table, key, on), look);
                widgets::switch_words(p, right, cy, tr(if on { "On" } else { "Off" }));
                hits.push((r, Hit::Toggle(table, key, !on)));
            }
            Control::Panel(name) => {
                let on = self.cfg.panels.iter().any(|p| p == name);
                widgets::switch_at(p, right, cy, self.slid("panels", name, on), look);
                widgets::switch_words(p, right, cy, tr(if on { "On" } else { "Off" }));
                hits.push((r, Hit::Panel(name, !on)));
            }
            Control::Choice { table, key, options, get } => {
                let names = labels(options);
                let cur = get(&self.cfg);
                let chosen = options.iter().position(|(v, _)| *v == cur);
                let x = right - widgets::segments_width(p, &names);
                let segs = widgets::segments(p, &ptr, x, cy, &names, chosen);
                hits.extend(segs.into_iter().zip(options.iter()).map(|(s, (v, _))| (s, Hit::Choice(table, key, v))));
            }
            Control::Slider { .. } => self.draw_slider(p, right, cy, i, row, ptr, hits),
            Control::Text { table, key, hint, .. } => self.draw_line(p, right, cy, (table, key, hint), ptr, hits),
            Control::Try(what) => {
                let mut x = right - self.control_w(p, row);
                for (label, kind) in *what {
                    let b = widgets::button(p, &ptr, x, cy - 15.0, tr(label));
                    x += b.w + 10.0;
                    hits.push((b, Hit::Summon(*kind)));
                }
            }
            Control::Hero => self.draw_hero(p, r, row, &ptr, hits),
            Control::PrayerToday => self.draw_today(p, r),
            Control::Cities => {
                let now = &self.cfg.prayer;
                for (i, City(city, arabic, country, _)) in CITIES.iter().enumerate() {
                    let on = now.city.trim().eq_ignore_ascii_case(city) && now.country.trim().eq_ignore_ascii_case(country);
                    let chip = pick_at(r, i);
                    widgets::chip(p, &ptr, chip, named(city, arabic), None, on);
                    hits.push((chip, Hit::City(i)));
                }
            }
            Control::Methods => {
                for (i, (n, whose, arabic)) in METHODS.iter().enumerate() {
                    let chip = pick_at(r, i);
                    widgets::chip(p, &ptr, chip, named(whose, arabic), None, self.cfg.prayer.method == *n);
                    hits.push((chip, Hit::Method(*n)));
                }
            }
            Control::Themes => self.draw_themes(p, r, hits),
            Control::Muted => {
                let hint = tr("None. Use the bell-off button on a notification to mute its app.");
                self.draw_chips(p, r, &self.cfg.notifications.muted_apps, hint, Hit::Unmute, hits);
            }
            Control::Skipped => {
                let hint = tr("None. Use the button on a clipboard item to skip its app.");
                self.draw_chips(p, r, &self.cfg.clipboard.skip_apps, hint, Hit::Unskip, hits);
            }
            Control::DataFolder => draw_data(p, &ptr, r, hits),
            Control::VoiceSetup => draw_voice(p, &ptr, r, &self.cfg.voice.model, hits),
            Control::VoiceModels => draw_models(p, &ptr, r, &self.cfg.voice.model, hits),
            Control::VoiceCommands => draw_commands(p, &ptr, r, hits),
            Control::VoiceExamples => draw_examples(p, r),
            Control::AdhanSound => draw_adhan(p, &ptr, r, &self.cfg.prayer.adhan_sound, hits),
            Control::RafiqiLook => draw_rafiqi(p, &ptr, r, self.copied, hits),
            Control::Backup => draw_backup(p, &ptr, r, &backup::state(), hits),
            Control::Updates => draw_updates(p, &ptr, r, &crate::update::status(), hits),
            Control::Language => self.draw_languages(p, r, hits),
            Control::Calendars => {
                let mut cal = Vec::new();
                calendars::draw(p, &ptr, r, self.provider, &mut cal);
                hits.extend(cal.into_iter().map(|(r, h)| (r, Hit::Cal(h))));
            }
            Control::AiAssistants | Control::AiAdd | Control::Player => {
                let mut got = Vec::new();
                match row.control {
                    Control::AiAssistants => apps::draw_assistants(p, &ptr, r, &self.cfg, &mut got),
                    Control::AiAdd => apps::draw_add(p, &ptr, r, &self.cfg, self.apps_said.map(tr), &mut got),
                    _ => apps::draw_player(p, &ptr, r, &self.cfg, &mut got),
                }
                hits.extend(got.into_iter().map(|(r, h)| (r, Hit::Apps(h))));
            }
        }
    }

    /// The row's name, and what it does under it; a block's sit at its top.
    fn draw_label(&self, p: &mut Painter, r: RectF, row: &Row) {
        let room = self.control_w(p, row);
        let w = r.w - 2.0 * INSET - if room > 0.0 { room + 16.0 } else { 0.0 };
        let has_desc = !row.desc.is_empty();
        let top = if row.control.is_block() || has_desc { r.y + 12.0 } else { r.y + (r.h - 20.0) / 2.0 };
        let label = TextStyle { size: 14.0, color: WHITE, ..TextStyle::default() };
        p.text(tr(row.label), RectF { x: r.x + INSET, y: top, w, h: 20.0 }, &label);
        if has_desc {
            let d = TextStyle { size: 12.0, color: faint(0xA8), ..TextStyle::default() };
            p.text(tr(row.desc), RectF { x: r.x + INSET, y: top + 21.0, w, h: 18.0 }, &d);
        }
    }

    fn draw_slider(&self, p: &mut Painter, right: f32, cy: f32, i: usize, row: &Row, ptr: Pointer, hits: &mut Vec<(RectF, Hit)>) {
        let Control::Slider { min, max, step, unit, get, .. } = &row.control else { return };
        let dragged = matches!(self.drag, Some((di, _, _)) if di == i);
        let v = match self.drag {
            Some((di, _, dv)) if di == i => dv,
            _ => get(&self.cfg),
        };
        let track = RectF { x: right - SLIDER_W, y: cy - 10.0, w: SLIDER_W, h: 20.0 };
        let hit = RectF { x: track.x - 10.0, y: cy - 14.0, w: track.w + 20.0, h: 28.0 };
        let look = if dragged { Look::Pressed } else { ptr.look(hit) };
        widgets::slider(p, track, (v - min) / (max - min), look);
        // Words in the text's font; numbers all as wide as each other.
        let st = TextStyle { size: 12.0, color: faint(0xC8), align: Align::Right, mono: *unit != MINUTES, ..TextStyle::default() };
        p.text(&value_words(v, *step, unit), RectF { x: track.x - VALUE_W, y: cy - 9.0, w: VALUE_W - 16.0, h: 18.0 }, &st);
        hits.push((hit, Hit::Slider(i, track)));
    }

    /// A line to type into, its right edge at `right`: what is set, or an
    /// example while nothing is; the words so far and a caret while typing.
    fn draw_line(&self, p: &mut Painter, right: f32, cy: f32, (table, key, hint): (&'static str, &'static str, &'static str), ptr: Pointer, hits: &mut Vec<(RectF, Hit)>) {
        let r = RectF { x: right - LINE_W, y: cy - 16.0, w: LINE_W, h: 32.0 };
        let typing = self.typing.as_ref().filter(|(t, k, _)| *t == table && *k == key);
        p.round_rect(r, R_CONTROL, if typing.is_some() { Rgba(0, 0, 0, 0x50) } else { lit(0x0B, ptr.look(r)) });
        p.round_rect_stroke(r, R_CONTROL, 1.0, faint(0x18));
        // Windows' own fields have a line under them, in the accent while typing.
        let under = if typing.is_some() { p.theme.accent } else { faint(0x70) };
        let thick = if typing.is_some() { 2.0 } else { 1.0 };
        p.round_rect(RectF { x: r.x + 1.0, y: r.y + r.h - thick, w: r.w - 2.0, h: thick }, 1.0, under);
        let inner = RectF { x: r.x + 12.0, w: r.w - 24.0, ..r };
        match typing {
            Some((.., field)) => field.draw(p, inner, "", 13.0),
            None => {
                let set = self.typed_text(table, key).unwrap_or_default();
                let (words, color) = if set.is_empty() { (tr(hint), faint(0x78)) } else { (set, WHITE) };
                p.text(words, inner, &TextStyle { size: 13.0, color, ..TextStyle::default() });
            }
        }
        hits.push((r, Hit::Type(table, key)));
    }

    /// His card: him, what he is for, and buttons to see him.
    fn draw_hero(&self, p: &mut Painter, r: RectF, row: &Row, ptr: &Pointer, hits: &mut Vec<(RectF, Hit)>) {
        let green = Rgba(0x3F, 0xB9, 0x84, 0xFF);
        let stage = RectF { x: r.x + 1.0, y: r.y + 1.0, w: STAGE_W, h: r.h - 2.0 };
        p.round_rect(stage, R_CARD, Rgba(green.0, green.1, green.2, 0x24));
        if let Some(((w, h), px)) = &self.figure {
            // From his head down to the waist, larger than all of him would be.
            let tall = stage.h * 1.62;
            let wide = tall * *w as f32 / *h as f32;
            p.push_clip(stage);
            p.pixels((*w, *h), px, RectF { x: stage.x + (stage.w - wide) / 2.0, y: stage.y + 14.0, w: wide, h: tall });
            p.pop_clip();
        }
        let x = stage.x + stage.w + 22.0;
        let w = r.x + r.w - INSET - x;
        p.text(tr(row.label), RectF { x, y: r.y + 22.0, w, h: 28.0 }, &TextStyle { size: 20.0, weight: 600, color: WHITE, ..TextStyle::default() });
        let st = TextStyle { size: 13.0, color: faint(0xC0), ellipsis: false, ..TextStyle::default() };
        p.text(tr(row.desc), RectF { x, y: r.y + 54.0, w, h: 40.0 }, &st);
        let buttons = [(tr("Say hello"), Hit::Summon(Kind::Hello)), (tr("Cheer"), Hit::Summon(Kind::Cheer)), (tr("Change his look"), Hit::ToLook)];
        draw_buttons(p, ptr, x, r.y + r.h - 48.0, buttons, hits);
    }

    /// Today's prayers side by side, the next one marked; or what is missing.
    fn draw_today(&self, p: &mut Painter, r: RectF) {
        let cfg = &self.cfg.prayer;
        let line = RectF { x: r.x + INSET, y: r.y + 12.0, w: r.w - 2.0 * INSET, h: 20.0 };
        let soft = TextStyle { size: 12.5, color: faint(0xB0), align: Align::Right, ..TextStyle::default() };
        let body = RectF { y: r.y + 44.0, h: r.h - 60.0, ..line };
        let missing = if !cfg.enabled {
            Some(tr("Switch prayer times on to see them here."))
        } else if cfg.city.trim().is_empty() || cfg.country.trim().is_empty() {
            Some(tr("Choose your city below."))
        } else if self.today.is_none() {
            Some(tr("Waiting for the times. If they don't come, check the city's name and the internet connection."))
        } else {
            None
        };
        if let Some(words) = missing {
            p.text(words, body, &TextStyle { size: 13.0, align: Align::Center, ellipsis: false, ..soft });
            return;
        }
        let Some((t, hijri)) = &self.today else { return };
        p.text(hijri, line, &soft);
        let now = crate::calendar::remind::now().rem_euclid(24 * 60) as u16;
        let all = day_of(t);
        let next = next_of(t, now);
        let gap = 8.0;
        let w = (body.w - gap * (all.len() - 1) as f32) / all.len() as f32;
        for (i, (latin, arabic, at)) in all.into_iter().enumerate() {
            let c = RectF { x: body.x + i as f32 * (w + gap), w, ..body };
            let on = i == next;
            let a = p.theme.accent;
            p.round_rect(c, R_CONTROL, if on { Rgba(a.0, a.1, a.2, 0x2C) } else { faint(0x0A) });
            if on {
                p.round_rect_stroke(c, R_CONTROL, 1.5, a);
            }
            let st = TextStyle { size: 12.0, color: faint(if on { 0xFF } else { 0xA8 }), align: Align::Center, ..TextStyle::default() };
            p.text(named(latin, arabic), RectF { y: c.y + 9.0, h: 17.0, ..c }, &st);
            p.text(&hour(at), RectF { y: c.y + 28.0, h: 22.0, ..c }, &TextStyle { size: 16.0, weight: 600, color: WHITE, ..st });
        }
    }

    fn draw_themes(&self, p: &mut Painter, r: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let in_row = themes_in_row(r.w);
        for (i, name) in self.cfg.theme_names().into_iter().enumerate() {
            let Some(t) = self.cfg.themes.get(name) else { continue };
            let x = r.x + INSET + (i % in_row) as f32 * (SWATCH_W + SWATCH_GAP);
            let card = RectF { x, y: r.y + 60.0 + (i / in_row) as f32 * SWATCH_STEP, w: SWATCH_W, h: 62.0 };
            let look = self.ptr.look(card);
            let ring = RectF { x: card.x - 3.5, y: card.y - 3.5, w: card.w + 7.0, h: card.h + 7.0 };
            if *name == self.cfg.theme {
                p.round_rect_stroke(ring, R_CARD + 2.0, 2.0, p.theme.accent);
            } else if look != Look::Idle {
                p.round_rect_stroke(ring, R_CARD + 2.0, 1.5, lit(0x40, look));
            }
            let fill = Rgba(t.tint.0, t.tint.1, t.tint.2, t.tint.3.max(0xD0));
            p.round_rect(card, R_CARD - 1.0, fill);
            p.sheen(card, R_CARD - 1.0, WHITE, 0x14);
            p.round_rect_stroke(card, R_CARD - 1.0, 1.0, faint(0x18));
            p.round_rect(RectF { x: card.x + 14.0, y: card.y + 14.0, w: 44.0, h: 10.0 }, 5.0, Rgba(t.text.0, t.text.1, t.text.2, 0xE0));
            p.circle(card.x + card.w - 18.0, card.y + 19.0, 5.0, t.accent);
            let st = TextStyle { size: 12.0, weight: 600, color: t.text, ..TextStyle::default() };
            p.text(&theme_name(name), RectF { x: card.x + 14.0, y: card.y + 34.0, w: card.w - 20.0, h: 18.0 }, &st);
            if look == Look::Pressed {
                p.round_rect(card, R_CARD - 1.0, Rgba(0, 0, 0, 0x30));
            }
            hits.push((card, Hit::Theme(name.to_string())));
        }
    }

    /// Every language as a chip; "Same as Windows" says which one that is.
    fn draw_languages(&self, p: &mut Painter, r: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let in_row = languages_in_row(r.w);
        // The chips share the card's width.
        let w = (r.w - 2.0 * INSET - (in_row - 1) as f32 * LANG_GAP) / in_row as f32;
        let chosen = chosen_language(&self.cfg.general.language);
        for (i, (code, name)) in languages().into_iter().enumerate() {
            let x = r.x + INSET + (i % in_row) as f32 * (w + LANG_GAP);
            let chip = RectF { x, y: r.y + LANG_TOP + (i / in_row) as f32 * LANG_STEP, w, h: LANG_H };
            let system = code == crate::i18n::SYSTEM;
            let sub = system.then(|| crate::i18n::windows_lang().native_name());
            widgets::chip(p, &self.ptr, chip, if system { tr(name) } else { name }, sub, code == chosen);
            hits.push((chip, Hit::Language(code)));
        }
    }

    /// A list of apps as chips, each with × to take it off; `hint` when empty.
    fn draw_chips(&self, p: &mut Painter, r: RectF, list: &[String], hint: &str, off: fn(String) -> Hit, hits: &mut Vec<(RectF, Hit)>) {
        let y = r.y + 58.0;
        if list.is_empty() {
            let st = TextStyle { size: 12.0, color: faint(0x80), ..TextStyle::default() };
            p.text(hint, RectF { x: r.x + INSET, y, w: r.w - 2.0 * INSET, h: 20.0 }, &st);
            return;
        }
        let st = TextStyle { size: 12.0, color: WHITE, ..TextStyle::default() };
        let mut x = r.x + INSET;
        for app in list {
            let w = p.text_width(app, &st).ceil() + 40.0;
            let chip = RectF { x, y, w, h: 28.0 };
            p.round_rect(chip, R_CONTROL, faint(0x14));
            p.round_rect_stroke(chip, R_CONTROL, 1.0, faint(0x14));
            p.text(app, RectF { x: chip.x + 12.0, w: chip.w - 34.0, ..chip }, &st);
            let x_btn = RectF { x: chip.x + chip.w - 26.0, w: 24.0, ..chip };
            widgets::cross(p, &self.ptr, x_btn, 9.0);
            hits.push((x_btn, off(app.clone())));
            x += w + 8.0;
        }
    }

    fn slider_of(&self, i: usize) -> Option<(&'static str, &'static str, f32, f32, f32)> {
        match self.pages[self.page].rows.get(i)?.control {
            Control::Slider { table, key, min, max, step, .. } => Some((table, key, min, max, step)),
            _ => None,
        }
    }
}

/// Where the sidebar's lines are before it scrolls.
struct NavSpots {
    /// The groups' captions, and the top of each.
    captions: Vec<(&'static str, f32)>,
    /// The top of each page's line, in the order of `pages`.
    pages: Vec<f32>,
    /// The link to the project this one is built on, after them.
    origin: f32,
    end: f32,
}

fn nav_spots() -> NavSpots {
    let (mut y, mut captions, mut pages) = (NAV_TOP, Vec::new(), Vec::new());
    for (caption, titles) in GROUPS {
        if !caption.is_empty() {
            captions.push((caption, y));
            y += NAV_CAPTION;
        }
        for _ in titles {
            pages.push(y);
            y += NAV_STEP;
        }
    }
    let origin = y + ORIGIN_GAP;
    NavSpots { captions, pages, origin, end: origin + NAV_H + 8.0 }
}

fn nav_line(y: f32) -> RectF {
    RectF { x: NAV_X, y, w: SIDEBAR_W - 2.0 * NAV_X, h: NAV_H }
}

/// A thin mark beside what scrolls: how much there is, and where this is in it.
fn thumb(p: &mut Painter, x: f32, view: RectF, scroll: f32, total: f32) {
    if total <= view.h + 1.0 {
        return;
    }
    let h = (view.h * view.h / total).max(28.0);
    let y = view.y + (view.h - h) * (scroll / (total - view.h)).clamp(0.0, 1.0);
    p.round_rect(RectF { x, y, w: 3.0, h }, 1.5, faint(0x38));
}

/// Today's prayers and the sunrise, in order: the name, in Arabic, the minute.
fn day_of(t: &Times) -> [(&'static str, &'static str, u16); 6] {
    [("Fajr", "الفجر", t.fajr), ("Sunrise", "الشروق", t.sunrise), ("Dhuhr", "الظهر", t.dhuhr), ("Asr", "العصر", t.asr), ("Maghrib", "المغرب", t.maghrib), ("Isha", "العشاء", t.isha)]
}

/// Which of them is the next prayer at `now`; after the last, the first again.
fn next_of(t: &Times, now: u16) -> usize {
    day_of(t).iter().enumerate().position(|(i, d)| i != 1 && d.2 > now).unwrap_or(0)
}

/// "5:17": which half of the day it is, the prayer's name says.
fn hour(minute: u16) -> String {
    format!("{}:{:02}", (minute / 60 + 11) % 12 + 1, minute % 60)
}

/// A slider's value as it is said beside it.
fn value_words(v: f32, step: f32, unit: &str) -> String {
    let n = slider_toml(v, step);
    match unit {
        MINUTES if v == 0.0 => tr("Off").into(),
        MINUTES => trf("{} min", &[&n]),
        _ => format!("{n}{unit}"),
    }
}

/// A sidebar line, as Windows' navigation draws it: lit under the pointer;
/// when chosen, on a lighter layer with a short accent bar at its start.
fn nav_item(p: &mut Painter, r: RectF, look: Look, on: bool, colour: Rgba, glyph: char, name: &str) {
    let fill = match (on, look) {
        (true, Look::Pressed) | (false, Look::Hover) => 0x0A,
        (true, _) => 0x0F,
        (false, Look::Pressed) => 0x06,
        (false, Look::Idle) => 0x00,
    };
    if fill > 0 {
        p.round_rect(r, R_CONTROL, faint(fill));
    }
    if on {
        let bar = RectF { x: r.x, y: r.y + (r.h - NAV_BAR_H) / 2.0, w: NAV_BAR_W, h: NAV_BAR_H };
        p.round_rect(bar, NAV_BAR_W / 2.0, p.theme.accent);
    }
    p.icon(glyph, RectF { x: r.x + 14.0, w: NAV_ICON, ..r }, NAV_ICON, colour);
    let st = TextStyle { size: 14.0, color: WHITE, ..TextStyle::default() };
    p.text(name, RectF { x: r.x + 44.0, w: r.w - 50.0, ..r }, &st);
}

/// The app's name over "Settings", beside its little notch.
fn draw_brand(p: &mut Painter) {
    let accent = p.theme.accent;
    p.round_rect(RectF { x: 20.0, y: 32.0, w: 26.0, h: 10.0 }, 5.0, Rgba(0, 0, 0, 0xFF));
    p.circle(41.0, 37.0, 2.0, accent);
    let title = TextStyle { size: 14.0, weight: 600, color: WHITE, ..TextStyle::default() };
    p.text(crate::BRAND, RectF { x: 56.0, y: 22.0, w: 172.0, h: 20.0 }, &title);
    let sub = TextStyle { size: 12.0, color: faint(0xA8), ..TextStyle::default() };
    p.text(tr("Settings"), RectF { x: 56.0, y: 41.0, w: 160.0, h: 16.0 }, &sub);
}

/// The page's title, large as Windows' Settings has it, with its one line under it.
/// What the window says when a change couldn't be saved.
fn why_unsaved(e: &SaveError) -> String {
    match e {
        SaveError::Disk(_) => trf("Not saved. Rafiqi can't write to its folder: {}", &[&config::data_dir().display()]),
        SaveError::Refused(_) => tr("Not saved. There is a mistake in config.toml.").into(),
    }
}

/// The page's title and what it is about, or `trouble` in its place.
fn draw_head(p: &mut Painter, page: &Page, trouble: Option<&str>, x: f32, w: f32) {
    let title = TextStyle { size: 28.0, weight: 600, color: WHITE, ..TextStyle::default() };
    p.text(tr(page.title), RectF { x, y: TITLE_Y, w, h: 38.0 }, &title);
    let sub = TextStyle { size: 13.0, color: if trouble.is_some() { TROUBLE } else { faint(0xA8) }, ..TextStyle::default() };
    p.text(trouble.unwrap_or(tr(page.subtitle)), RectF { x, y: SUBTITLE_Y, w, h: 20.0 }, &sub);
}

/// Between two settings' cards in a group.
const ROW_GAP: f32 = 4.0;

/// A row's card: its rect, a little in from the next row on each side it has one.
fn row_card(r: RectF, first: bool, last: bool) -> RectF {
    let top = if first { 0.0 } else { ROW_GAP / 2.0 };
    let bottom = if last { 0.0 } else { ROW_GAP / 2.0 };
    RectF { y: r.y + top, h: r.h - top - bottom, ..r }
}

/// A row: without a description, and with one.
const ROW_H: f32 = 50.0;
const ROW_DESC_H: f32 = 64.0;

/// A slider's track, and the room for its value to its left.
const SLIDER_W: f32 = 220.0;
const VALUE_W: f32 = 80.0;

/// A line to type into.
const LINE_W: f32 = 240.0;

/// His card, the part of it he stands in, and how large his picture is kept.
const HERO_H: f32 = 156.0;
const STAGE_W: f32 = 150.0;
const FIGURE_PX: u32 = 520;
const TODAY_H: f32 = 118.0;

/// Chips to pick one of many: the first line's top, and one chip.
const PICK_TOP: f32 = 62.0;
const PICK_W: f32 = 140.0;
const PICK_H: f32 = 34.0;
const PICK_GAP: f32 = 8.0;

fn picks_in_row(w: f32) -> usize {
    ((w - 2.0 * INSET + PICK_GAP) / (PICK_W + PICK_GAP)).max(1.0) as usize
}

/// Where the `i`th chip of a card at `r` is: they share its width.
fn pick_at(r: RectF, i: usize) -> RectF {
    let n = picks_in_row(r.w);
    let w = (r.w - 2.0 * INSET - (n - 1) as f32 * PICK_GAP) / n as f32;
    RectF { x: r.x + INSET + (i % n) as f32 * (w + PICK_GAP), y: r.y + PICK_TOP + (i / n) as f32 * (PICK_H + PICK_GAP), w, h: PICK_H }
}

fn picks_height(n: usize, w: f32) -> f32 {
    PICK_TOP + n.div_ceil(picks_in_row(w)) as f32 * (PICK_H + PICK_GAP) - PICK_GAP + 18.0
}

/// Theme cards.
const SWATCH_W: f32 = 104.0;
const SWATCH_GAP: f32 = 14.0;
const SWATCH_STEP: f32 = 76.0;

/// Language chips: from the row's top to the first, their least width and
/// their height, and the step from one line of them to the next.
const LANG_TOP: f32 = 60.0;
const LANG_W: f32 = 130.0;
const LANG_H: f32 = 42.0;
const LANG_GAP: f32 = 10.0;
const LANG_STEP: f32 = LANG_H + LANG_GAP;

fn languages_in_row(w: f32) -> usize {
    ((w - 2.0 * INSET + LANG_GAP) / (LANG_W + LANG_GAP)).max(1.0) as usize
}

/// The language row's height in a card this wide.
fn language_height(w: f32) -> f32 {
    LANG_TOP + languages().len().div_ceil(languages_in_row(w)) as f32 * LANG_STEP - LANG_GAP + 20.0
}

/// How many fit side by side in a row this wide.
fn themes_in_row(w: f32) -> usize {
    ((w - 2.0 * INSET + SWATCH_GAP) / (SWATCH_W + SWATCH_GAP)).max(1.0) as usize
}

fn row_height(r: &Row, w: f32, cfg: &Config) -> f32 {
    match r.control {
        Control::Themes => 66.0 + cfg.themes.len().div_ceil(themes_in_row(w)) as f32 * SWATCH_STEP,
        Control::AiAssistants => apps::assistants_height(cfg, w),
        Control::AiAdd => apps::add_height(cfg, w),
        Control::Player => apps::player_height(cfg, w),
        Control::Muted | Control::Skipped => 100.0,
        Control::DataFolder => 150.0,
        Control::AdhanSound => 132.0,
        Control::Hero => HERO_H,
        Control::PrayerToday => TODAY_H,
        Control::Cities => picks_height(CITIES.len(), w),
        Control::Methods => picks_height(METHODS.len(), w),
        Control::VoiceSetup => 172.0,
        Control::VoiceModels => 134.0 + crate::voice::engine::models().len() as f32 * BUTTON_ROW_H,
        Control::VoiceCommands => commands_height(),
        Control::VoiceExamples => 62.0 + examples().len() as f32 * 24.0,
        Control::RafiqiLook => RAFIQI_TOP + custom::POSES.len() as f32 * BUTTON_ROW_H + 66.0,
        Control::Backup => if backup_words(&backup::state()).is_some() { 134.0 } else { 108.0 },
        Control::Updates => {
            let rows = button_rows(&update_buttons(&crate::update::status()).map(|(label, _)| label), w - 2.0 * INSET).last().map_or(0, |last| *last);
            112.0 + rows as f32 * BUTTON_ROW
        }
        Control::Calendars => calendars::height(feeds::feeds().len()),
        Control::Language => language_height(w),
        _ if r.desc.is_empty() => ROW_H,
        _ => ROW_DESC_H,
    }
}

/// The words of a choice's options, in the current language.
fn labels(options: &[(&'static str, &'static str)]) -> Vec<&'static str> {
    options.iter().map(|(_, l)| tr(l)).collect()
}

/// With Windows' transparency off there is no acrylic: paint a deep
/// background with soft colour glows so the frosted cards still read as glass.
pub fn aurora(p: &mut Painter, w: f32, h: f32) {
    p.round_rect(RectF { x: 0.0, y: 0.0, w, h }, 0.0, Rgba(0x0E, 0x0E, 0x14, 0xFF));
    let a = p.theme.accent;
    for (cx, cy, r, c) in [
        (w * 0.85, h * 0.10, h * 0.70, Rgba(a.0, a.1, a.2, 0x40)),
        (w * 0.30, h * 1.00, h * 0.80, Rgba(0x8A, 0x3F, 0xFC, 0x55)),
        (w * 0.02, h * 0.15, h * 0.45, Rgba(0xFF, 0x3D, 0x9A, 0x38)),
    ] {
        p.glow(cx, cy, r, c);
    }
}

fn draw_data(p: &mut Painter, ptr: &Pointer, r: RectF, hits: &mut Vec<(RectF, Hit)>) {
    let mono = TextStyle { size: 12.0, color: faint(0xD8), mono: true, ..TextStyle::default() };
    let dir = config::data_dir();
    p.text(&dir.to_string_lossy(), RectF { x: r.x + INSET, y: r.y + 58.0, w: r.w - 2.0 * INSET, h: 18.0 }, &mono);
    draw_buttons(p, ptr, r.x + INSET, r.y + 86.0, [(tr("Open data folder"), Hit::OpenData), (tr("Open config file"), Hit::OpenConfig)], hits);
    let ident = if crate::notifications::listener::has_package_identity() { tr("Notifications: set up") } else { tr("Notifications: not set up yet: see the Notifications tab") };
    let st = TextStyle { size: 11.5, color: faint(0x88), ..TextStyle::default() };
    p.text(ident, RectF { x: r.x + INSET, y: r.y + 124.0, w: r.w - 2.0 * INSET, h: 18.0 }, &st);
}

/// From the Rafiqi card's top to its first picture, and from one to the next.
const RAFIQI_TOP: f32 = 62.0;
const BUTTON_ROW_H: f32 = 40.0;

fn draw_rafiqi(p: &mut Painter, ptr: &Pointer, r: RectF, copied: Option<usize>, hits: &mut Vec<(RectF, Hit)>) {
    let st = TextStyle { size: 12.5, color: faint(0xD8), ..TextStyle::default() };
    let mut y = r.y + RAFIQI_TOP;
    for (i, (name, label, _)) in custom::POSES.iter().enumerate() {
        let (mark, colour) = match custom::file(name) {
            Some(_) => ('\u{E73E}', p.theme.accent),
            None => ('\u{EA3A}', faint(0x60)),
        };
        let x = r.x + INSET;
        p.icon(mark, RectF { x, y, w: 16.0, h: 30.0 }, 14.0, colour);
        p.text(tr(label), RectF { x: x + 28.0, y, w: r.w * 0.45, h: 30.0 }, &st);
        let word = if copied == Some(i) { tr("Copied") } else { tr("Copy prompt") };
        let b = widgets::button(p, ptr, r.x + r.w - INSET - widgets::button_width(p, word), y, word);
        // The name the picture is saved under, just before its button.
        let named = TextStyle { size: 12.0, color: faint(0x88), align: Align::Right, mono: true, ..TextStyle::default() };
        p.text(&format!("{name}.png"), RectF { x: b.x - 140.0, y, w: 126.0, h: 30.0 }, &named);
        hits.push((b, Hit::RafiqiPrompt(i)));
        y += BUTTON_ROW_H;
    }
    draw_buttons(p, ptr, r.x + INSET, y + 4.0, [(tr("Open pictures folder"), Hit::RafiqiFolder), (tr("Back to the first Rafiqi"), Hit::RafiqiOriginal)], hits);
    let note = TextStyle { size: 11.5, color: faint(0x88), ..TextStyle::default() };
    let words = tr("Make the standing one first and attach it with the others. He cuts out the movements himself.");
    p.text(words, RectF { x: r.x + INSET, y: y + 40.0, w: r.w - 2.0 * INSET, h: 18.0 }, &note);
}

/// A model of the user's own by its file's name.
fn model_name(model: &str) -> &str {
    model.rsplit(['\\', '/']).next().unwrap_or(model)
}

fn draw_voice(p: &mut Painter, ptr: &Pointer, r: RectF, model: &str, hits: &mut Vec<(RectF, Hit)>) {
    use crate::voice::engine;
    let st = TextStyle { size: 12.5, color: faint(0xD8), ..TextStyle::default() };
    let line = |y: f32| RectF { x: r.x + INSET, y: r.y + y, w: r.w - 2.0 * INSET, h: 18.0 };
    let loading = engine::progress() < engine::IDLE;
    let ready = engine::ready(model);
    let state = match engine::progress() {
        engine::FAILED => format!("✕  {}", tr("The download didn't work. Check the internet and try again.")),
        n if n < engine::IDLE => trf("Downloading… {}%", &[&n]),
        _ if ready => format!("✓  {}", trf("Ready, with the model {}", &[&model_name(model)])),
        _ => format!("○  {}", tr("Needs one download, from GitHub and Hugging Face")),
    };
    p.text(&state, line(52.0), &st);
    if loading {
        let bar = RectF { h: 5.0, ..line(78.0) };
        p.progress(bar, engine::progress() as f32 / 100.0, p.theme.accent);
    }
    let y = r.y + 90.0;
    if ready {
        let test = if crate::voice::busy() { tr("I've finished") } else { tr("Try the microphone") };
        draw_buttons(p, ptr, r.x + INSET, y, [(test, Hit::VoiceTest)], hits);
    } else if !loading {
        draw_buttons(p, ptr, r.x + INSET, y, [(tr("Download"), Hit::VoiceDownload)], hits);
    }
    let said = crate::voice::said();
    let words = if said.is_empty() { tr("The test only says what it heard. It does nothing.") } else { &said };
    p.text(words, line(134.0), &TextStyle { color: faint(0xA8), ..st });
}

/// Whether the computer's actions are listed on the commands' card, and
/// which kind. There is one Settings window, and this is only how it looks.
static ACTIONS_SHOWN: AtomicBool = AtomicBool::new(false);
static ACTION_KIND: AtomicUsize = AtomicUsize::new(0);

const KINDS: [&str; 4] = [k!("This PC"), k!("App windows"), k!("Media"), k!("Tools")];
/// Each action's id, its icon and its kind.
const TILES: [(&str, char, usize); 21] = [
    ("lock", '\u{E72E}', 0),
    ("sleep", '\u{E708}', 0),
    ("shutdown", '\u{E7E8}', 0),
    ("restart", '\u{E777}', 0),
    ("cancel", '\u{E711}', 0),
    ("desktop", '\u{E7F4}', 1),
    ("close", '\u{E8BB}', 1),
    ("switch", '\u{E8AB}', 1),
    ("maximize", '\u{E922}', 1),
    ("minimize", '\u{E921}', 1),
    ("play", '\u{E768}', 2),
    ("next", '\u{E893}', 2),
    ("prev", '\u{E892}', 2),
    ("shot", '\u{E722}', 2),
    ("taskman", '\u{E9D9}', 3),
    ("files", '\u{E8B7}', 3),
    ("copy", '\u{E8C8}', 3),
    ("paste", '\u{E77F}', 3),
    ("undo", '\u{E7A7}', 3),
    ("save", '\u{E74E}', 3),
    ("enter", '\u{E751}', 3),
];
const COLUMNS: usize = 5;
const TILE_H: f32 = 68.0;
const BAR_H: f32 = 44.0;
const PHRASE_H: f32 = 40.0;
/// A phrase's own buttons, with the space after each.
const PHRASE_BUTTON: f32 = 116.0;
const EMPTY_H: f32 = 64.0;
const GAP: f32 = 8.0;

/// The phrase being typed over: its command, its place and the words.
static EDITING: Mutex<Option<(usize, usize, Field)>> = Mutex::new(None);

fn editing() -> MutexGuard<'static, Option<(usize, usize, Field)>> {
    EDITING.lock().unwrap_or_else(|e| e.into_inner())
}

/// A command's card: what it does, its phrases and its own buttons.
fn command_h(phrases: usize) -> f32 {
    34.0 + phrases as f32 * PHRASE_H + 44.0
}

fn kind_rows(kind: usize) -> usize {
    TILES.iter().filter(|t| t.2 == kind).count().div_ceil(COLUMNS)
}

fn commands_height() -> f32 {
    let actions = if ACTIONS_SHOWN.load(Ordering::Relaxed) { 46.0 + kind_rows(ACTION_KIND.load(Ordering::Relaxed)) as f32 * (TILE_H + GAP) + GAP } else { 0.0 };
    let all = crate::voice::commands();
    let list = if all.is_empty() { EMPTY_H } else { all.iter().map(|c| command_h(c.say.len()) + GAP).sum() };
    52.0 + 28.0 + BAR_H + 14.0 + actions + list + 10.0
}

/// What a command does, in words.
fn does(target: &str) -> String {
    match target.strip_prefix("do:").and_then(crate::voice::act::action) {
        Some(a) => tr(a.label).to_string(),
        // A path by its last part; links and the rest as written.
        None => match target.rsplit_once('\\') {
            Some((_, name)) if !name.is_empty() && !target.contains("://") => name.to_string(),
            _ => target.to_string(),
        },
    }
}

/// A large button with an icon: its words beside it in a `wide` one, under
/// it in a tile.
fn tile_button(p: &mut Painter, ptr: &Pointer, r: RectF, glyph: char, words: &str, on: bool, wide: bool) {
    let fill = match ptr.look(r) {
        Look::Pressed => 0x08,
        Look::Hover => 0x1C,
        Look::Idle => 0x0E,
    };
    let accent = p.theme.accent;
    p.round_rect(r, 8.0, faint(fill));
    p.round_rect_stroke(r, 8.0, 1.0, if on { accent } else { faint(0x14) });
    let st = TextStyle { size: 12.5, color: faint(0xE8), align: Align::Center, ellipsis: true, ..TextStyle::default() };
    if wide {
        let width = p.text_width(words, &st).ceil().min(r.w - 40.0);
        let x = r.x + (r.w - width - 26.0) / 2.0;
        p.icon(glyph, RectF { x, y: r.y, w: 18.0, h: r.h }, 15.0, accent);
        p.text(words, RectF { x: x + 26.0, y: r.y, w: width + 1.0, h: r.h }, &st);
    } else {
        p.icon(glyph, RectF { x: r.x, y: r.y + 11.0, w: r.w, h: 22.0 }, 19.0, accent);
        p.text(words, RectF { x: r.x + 6.0, y: r.y + 42.0, w: r.w - 12.0, h: 18.0 }, &st);
    }
}

/// The `i`th of `of` equal places across `r`.
fn place(r: RectF, i: usize, of: usize) -> RectF {
    let w = (r.w - GAP * (of - 1) as f32) / of as f32;
    RectF { x: r.x + i as f32 * (w + GAP), w, ..r }
}

fn draw_commands(p: &mut Painter, ptr: &Pointer, r: RectF, hits: &mut Vec<(RectF, Hit)>) {
    let all = crate::voice::commands();
    let st = TextStyle { size: 13.5, weight: 600, color: faint(0xF0), ellipsis: true, ..TextStyle::default() };
    let dim = TextStyle { size: 11.5, color: faint(0x90), ellipsis: true, ..TextStyle::default() };
    let (x, w) = (r.x + INSET, r.w - 2.0 * INSET);
    let line = |y: f32, h: f32| RectF { x, y, w, h };
    let mut y = r.y + 52.0;
    let said = crate::voice::said();
    let words = if said.is_empty() { tr("Choose what it does, then say the sentence for it") } else { &said };
    p.text(words, line(y, 18.0), &dim);
    y += 28.0;

    let shown = ACTIONS_SHOWN.load(Ordering::Relaxed);
    if crate::voice::busy() {
        let b = line(y, BAR_H);
        tile_button(p, ptr, b, '\u{E71A}', tr("Stop recording"), true, true);
        hits.push((b, Hit::VoiceStop));
    } else {
        let bar = [('\u{E8E5}', tr("File or app"), Hit::VoiceAdd), ('\u{E7F8}', tr("Control the PC"), Hit::VoiceActions), ('\u{E70F}', tr("Edit the file"), Hit::VoiceFile)];
        for (i, (glyph, words, hit)) in bar.into_iter().enumerate() {
            let b = place(line(y, BAR_H), i, 3);
            tile_button(p, ptr, b, glyph, words, shown && i == 1, true);
            hits.push((b, hit));
        }
    }
    y += BAR_H + 14.0;

    if shown {
        let kind = ACTION_KIND.load(Ordering::Relaxed);
        for (i, name) in KINDS.iter().enumerate() {
            let b = place(line(y, 32.0), i, KINDS.len());
            let on = i == kind;
            p.round_rect(b, 16.0, if on { faint(0x22) } else if ptr.look(b) == Look::Idle { faint(0x08) } else { faint(0x14) });
            p.text(tr(name), b, &TextStyle { size: 12.0, color: if on { faint(0xFF) } else { faint(0xA0) }, align: Align::Center, ..TextStyle::default() });
            hits.push((b, Hit::VoiceKind(i)));
        }
        y += 46.0;
        let of_kind = TILES.iter().filter(|t| t.2 == kind).enumerate();
        for (n, (id, glyph, _)) in of_kind {
            let Some(at) = crate::voice::act::ACTIONS.iter().position(|a| a.id == *id) else { continue };
            let b = place(line(y + (n / COLUMNS) as f32 * (TILE_H + GAP), TILE_H), n % COLUMNS, COLUMNS);
            tile_button(p, ptr, b, *glyph, tr(crate::voice::act::ACTIONS[at].label), false, false);
            hits.push((b, Hit::VoiceAction(at)));
        }
        y += kind_rows(kind) as f32 * (TILE_H + GAP) + GAP;
    }

    if all.is_empty() {
        let b = line(y, EMPTY_H - 8.0);
        p.round_rect_stroke(b, 8.0, 1.0, faint(0x14));
        p.text(tr("No commands of your own yet"), b, &TextStyle { align: Align::Center, ..dim });
        return;
    }
    let typing = editing().as_ref().map(|(i, n, f)| (*i, *n, f.text.clone()));
    for (i, c) in all.iter().enumerate() {
        let card = line(y, command_h(c.say.len()));
        p.round_rect(card, 8.0, faint(0x07));
        p.round_rect_stroke(card, 8.0, 1.0, faint(0x10));
        let inner = |top: f32, h: f32| RectF { x: card.x + 14.0, y: card.y + top, w: card.w - 28.0, h };
        p.text(&c.run.iter().map(|t| does(t)).collect::<Vec<_>>().join("  ·  "), inner(10.0, 18.0), &TextStyle { size: 12.0, ..dim });
        for (n, words) in c.say.iter().enumerate() {
            let row = inner(34.0 + n as f32 * PHRASE_H, 34.0);
            let open = typing.as_ref().filter(|t| t.0 == i && t.1 == n);
            p.round_rect(row, 6.0, faint(0x0A));
            if open.is_some() {
                p.round_rect_stroke(row, 6.0, 1.0, p.theme.accent);
            }
            let shown = open.map_or_else(|| in_quotes(words), |t| format!("{}|", t.2));
            p.text(&shown, RectF { x: row.x + 12.0, w: (row.w - 3.0 * PHRASE_BUTTON - 24.0).max(40.0), ..row }, &st);
            let buttons: Vec<(char, &str, Hit)> = if open.is_some() {
                vec![('\u{E73E}', tr("Save"), Hit::VoiceSave), ('\u{E711}', tr("Cancel"), Hit::VoiceCancel)]
            } else {
                let mut all = vec![('\u{E70F}', tr("Edit"), Hit::VoiceEdit(i, n)), ('\u{E720}', tr("Record"), Hit::VoiceAgain(i, n))];
                if c.say.len() > 1 {
                    all.push(('\u{E74D}', tr("Delete"), Hit::VoiceDrop(i, n)));
                }
                all
            };
            for (k, (glyph, words, hit)) in buttons.into_iter().rev().enumerate() {
                let b = RectF { x: row.x + row.w + 2.0 - (k + 1) as f32 * PHRASE_BUTTON, y: row.y + 3.0, w: PHRASE_BUTTON - 6.0, h: 28.0 };
                tile_button(p, ptr, b, glyph, words, false, true);
                hits.push((b, hit));
            }
        }
        let foot = [('\u{E768}', tr("Try it"), Hit::VoiceRun(i)), ('\u{E710}', tr("Another phrase"), Hit::VoiceAlso(i)), ('\u{E74D}', tr("Delete command"), Hit::VoiceRemove(i))];
        for (n, (glyph, words, hit)) in foot.into_iter().enumerate() {
            let b = place(inner(34.0 + c.say.len() as f32 * PHRASE_H + 2.0, 32.0), n, 3);
            tile_button(p, ptr, b, glyph, words, false, true);
            hits.push((b, hit));
        }
        y += command_h(c.say.len()) + GAP;
    }
}

fn draw_models(p: &mut Painter, ptr: &Pointer, r: RectF, current: &str, hits: &mut Vec<(RectF, Hit)>) {
    use crate::voice::engine;
    let all = engine::models();
    let st = TextStyle { size: 12.5, color: faint(0xD8), ..TextStyle::default() };
    let dim = TextStyle { size: 11.5, color: faint(0x88), ..TextStyle::default() };
    let mut y = r.y + 52.0;
    p.text(tr("Choose one you have, or add a ggml file (.bin) from this PC"), RectF { x: r.x + INSET, y, w: r.w - 2.0 * INSET, h: 18.0 }, &dim);
    y += 28.0;
    for (i, (name, label)) in all.iter().enumerate() {
        let on = name == current;
        let mark = if on { "●" } else { "○" };
        p.text(&format!("{mark}  {label}"), RectF { x: r.x + INSET, y: y + 6.0, w: r.w - 2.0 * INSET - 260.0, h: 18.0 }, &st);
        let gone = tr("Delete");
        let x = r.x + r.w - INSET - widgets::button_width(p, gone);
        hits.push((widgets::button(p, ptr, x, y, gone), Hit::VoiceForget(i)));
        let word = if on { tr("In use") } else { tr("Use") };
        let pick = widgets::button(p, ptr, x - 8.0 - widgets::button_width(p, word), y, word);
        hits.push((pick, Hit::VoiceUse(i)));
        y += BUTTON_ROW_H;
    }
    let has = |n: &str| engine::has_model(n);
    let get = |n: &'static str| if has(n) { None } else { Some(Hit::VoiceGet(n)) };
    let mut x = r.x + INSET;
    let fetch = |name: &str| trf("Download {}", &[&name]);
    for (label, hit) in [(tr("Choose a file").to_string(), Some(Hit::VoiceBrowse)), (fetch("base"), get("base")), (fetch("small"), get("small"))] {
        if let Some(hit) = hit {
            let b = widgets::button(p, ptr, x, y + 8.0, &label);
            hits.push((b, hit));
            x += b.w + BUTTON_GAP;
        }
    }
}

fn in_quotes(words: &str) -> String {
    if crate::i18n::from_the_right() { format!("«{words}»") } else { format!("“{words}”") }
}

/// What can be said: in Arabic when that is shown, else in English, the two
/// languages the commands know. The last line says what any name does.
fn examples() -> Vec<String> {
    use crate::voice::intent::{EXAMPLES_AR, EXAMPLES_EN};
    let (all, any) = if crate::i18n::from_the_right() { (EXAMPLES_AR, "«افتح كورس data engineering»") } else { (EXAMPLES_EN, "“Open data engineering”") };
    let mut lines: Vec<String> = all.iter().map(|line| line.iter().map(|s| in_quotes(s)).collect::<Vec<_>>().join("  ·  ")).collect();
    lines.push(format!("{any}: {}", tr("finds it by name in your files")));
    lines
}

fn draw_examples(p: &mut Painter, r: RectF) {
    let st = TextStyle { size: 12.5, color: faint(0xD8), ..TextStyle::default() };
    for (i, words) in examples().iter().enumerate() {
        p.text(words, RectF { x: r.x + INSET, y: r.y + 50.0 + i as f32 * 24.0, w: r.w - 2.0 * INSET, h: 18.0 }, &st);
    }
}

fn draw_adhan(p: &mut Painter, ptr: &Pointer, r: RectF, path: &str, hits: &mut Vec<(RectF, Hit)>) {
    let st = TextStyle { size: 12.0, color: faint(0xD8), ..TextStyle::default() };
    let line = RectF { x: r.x + INSET, y: r.y + 58.0, w: r.w - 2.0 * INSET, h: 18.0 };
    let y = r.y + 86.0;
    if path.is_empty() {
        p.text(tr("No file chosen"), line, &st);
        draw_buttons(p, ptr, line.x, y, [(tr("Choose a file"), Hit::AdhanChoose)], hits);
        return;
    }
    let name = std::path::Path::new(path).file_name().map_or(path.into(), |n| n.to_string_lossy());
    p.text(&name, line, &st);
    let play = if crate::prayer::playing() { (tr("Stop"), Hit::AdhanStop) } else { (tr("Play"), Hit::AdhanTry) };
    draw_buttons(p, ptr, line.x, y, [play, (tr("Choose a file"), Hit::AdhanChoose), (tr("Remove"), Hit::AdhanRemove)], hits);
}

fn draw_buttons<const N: usize>(p: &mut Painter, ptr: &Pointer, mut x: f32, y: f32, all: [(&str, Hit); N], hits: &mut Vec<(RectF, Hit)>) {
    for (label, hit) in all {
        let b = widgets::button(p, ptr, x, y, label);
        hits.push((b, hit));
        x += b.w + 10.0;
    }
}

fn backup_words(s: &backup::State) -> Option<&'static str> {
    use backup::State;
    match s {
        State::Idle | State::Choosing => None,
        State::Saved => Some(tr("Saved. Anyone who has the file can read the notes in it.")),
        State::Ready => Some(tr("This replaces your settings, notes, tasks and reminders.")),
        State::Trouble(t) => Some(tr(t)),
    }
}

fn draw_backup(p: &mut Painter, ptr: &Pointer, r: RectF, s: &backup::State, hits: &mut Vec<(RectF, Hit)>) {
    let buttons = match s {
        backup::State::Ready => [(tr("Restore and restart"), Hit::Restore), (tr("Cancel"), Hit::ForgetBackup)],
        _ => [(tr("Export"), Hit::Export), (tr("Restore"), Hit::ChooseBackup)],
    };
    draw_buttons(p, ptr, r.x + INSET, r.y + 62.0, buttons, hits);
    if let Some(words) = backup_words(s) {
        let st = TextStyle { size: 12.0, color: faint(0xD8), ..TextStyle::default() };
        p.text(words, RectF { x: r.x + INSET, y: r.y + 104.0, w: r.w - 2.0 * INSET, h: 18.0 }, &st);
    }
}

/// Where things stand (if there is anything to say), and what the button is for.
fn update_words(s: &Status) -> (Option<String>, &'static str, Hit) {
    let check = |words: &str| ((!words.is_empty()).then(|| words.to_string()), tr("Check for updates"), Hit::CheckUpdate);
    match s {
        Status::Unknown if crate::store::STORE => check(tr("Updates come from the Microsoft Store")),
        Status::Unknown => check(""),
        Status::Looking => check(tr("Looking…")),
        Status::Latest => check(tr("This is the newest")),
        Status::Trouble => check(tr("GitHub couldn't be asked")),
        Status::Ready(o) => (Some(trf("{} is ready", &[&o.version])), tr("Install and restart"), Hit::InstallUpdate),
    }
}

fn draw_updates(p: &mut Painter, ptr: &Pointer, r: RectF, status: &Status, hits: &mut Vec<(RectF, Hit)>) {
    let (words, ..) = update_words(status);
    let st = TextStyle { size: 12.0, color: faint(0xD8), ..TextStyle::default() };
    let version = trf("Version {}", &[&env!("CARGO_PKG_VERSION")]);
    let line = match words {
        Some(w) => format!("{version} · {w}"),
        None => version,
    };
    p.text(&line, RectF { x: r.x + INSET, y: r.y + 40.0, w: r.w - 2.0 * INSET, h: 18.0 }, &st);
    let all = update_buttons(status);
    let rows = button_rows(&all.each_ref().map(|(label, _)| *label), r.w - 2.0 * INSET);
    let mut x = r.x + INSET;
    for (i, (label, hit)) in all.into_iter().enumerate() {
        if i > 0 && rows[i] != rows[i - 1] {
            x = r.x + INSET;
        }
        let b = widgets::button(p, ptr, x, r.y + 68.0 + rows[i] as f32 * BUTTON_ROW, label);
        hits.push((b, hit));
        x += b.w + BUTTON_GAP;
    }
}

const BUTTON_GAP: f32 = 10.0;
/// From one line of buttons to the next.
const BUTTON_ROW: f32 = 40.0;

/// The buttons under the version.
fn update_buttons(status: &Status) -> [(&'static str, Hit); 3] {
    let (_, label, hit) = update_words(status);
    [(label, hit), (tr("Project page"), Hit::Project), (tr("Based on PixelPerch"), Hit::Origin)]
}

/// Which line each button goes on in a card `w` wide. The widths are
/// estimates on the large side, so none reaches past the card.
fn button_rows(labels: &[&str], w: f32) -> Vec<usize> {
    let width = |s: &str| 40.0 + s.chars().map(|c| if c as u32 >= 0x2E80 { 13.5 } else { 7.5 }).sum::<f32>();
    let (mut x, mut row) = (0.0, 0);
    labels
        .iter()
        .map(|s| {
            let b = width(s);
            if x > 0.0 && x + b > w {
                (x, row) = (0.0, row + 1);
            }
            x += b + BUTTON_GAP;
            row
        })
        .collect()
}

/// What a theme card says: the built-in ones in the current language,
/// one of the user's own as it is named.
fn theme_name(name: &str) -> String {
    let builtin = match name {
        config::WALLPAPER_THEME => k!("Wallpaper"),
        "glass" => k!("Glass"),
        "mono" => k!("Mono"),
        "black" => k!("Black"),
        "graphite" => k!("Graphite"),
        "light" => k!("Light"),
        "ocean" => k!("Ocean"),
        "forest" => k!("Forest"),
        "sunset" => k!("Sunset"),
        "rose" => k!("Rose"),
        "violet" => k!("Violet"),
        "midnight" => k!("Midnight"),
        "neon" => k!("Neon"),
        "emerald" => k!("Emerald"),
        "gold" => k!("Gold"),
        "crimson" => k!("Crimson"),
        "coffee" => k!("Coffee"),
        "snow" => k!("Snow"),
        "sakura" => k!("Sakura"),
        "sky" => k!("Sky"),
        "sand" => k!("Sand"),
        _ => return capitalise(name),
    };
    tr(builtin).to_string()
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

fn read_config() -> Config {
    let text = std::fs::read_to_string(config::config_path()).unwrap_or_default();
    config::parse(&text).unwrap_or_default()
}

fn shell_open(path: &str) {
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(path), None, None, SW_SHOWNORMAL);
    }
}

/// Where each row starts below the top of the page's content, and how tall
/// it all is: the rows of a card touch, and cards stand `CARD_GAP` apart.
fn stack(heights: &[f32], cards: &[Range<usize>], heads: &[bool]) -> (Vec<f32>, f32) {
    let mut ys = vec![0.0; heights.len()];
    let mut y = 0.0;
    for (k, card) in cards.iter().enumerate() {
        if k > 0 {
            y += CARD_GAP;
        }
        if heads.get(card.start) == Some(&true) {
            y += HEAD_H;
        }
        for i in card.clone() {
            ys[i] = y;
            y += heights[i];
        }
    }
    (ys, y)
}

/// Which rows have words over their card.
fn heads(rows: &[Row]) -> Vec<bool> {
    rows.iter().map(|r| !r.head.is_empty()).collect()
}

/// The place of the topmost thing under the pointer, if any.
fn under(hits: &[(RectF, Hit)], at: Option<(f32, f32)>) -> Option<RectF> {
    let (x, y) = at?;
    hits.iter().rev().map(|(r, _)| *r).find(|r| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window at its first size, less the title bar.
    const W: f32 = START_W;
    const H: f32 = START_H - 32.0;

    fn view(title: &str, ptr: Pointer) -> View {
        let pages = pages();
        let page = pages.iter().position(|p| p.title == title).expect("page");
        let mut v = View { pages, page, cfg: Config::default(), scroll: 0.0, nav_scroll: 0.0, typing: None, figure: None, figure_of: None, today: None, drag: None, provider: 0, apps_said: None, copied: None, unsaved: None, ptr, size: (W, H), flip: None };
        v.clamp_scroll();
        v
    }

    fn drawn(name: &str, v: &View) -> Vec<(RectF, Hit)> {
        let mut hits = Vec::new();
        crate::ui::painter::shot::take(name, W as u32, H as u32, |p| v.draw(p, true, &mut hits));
        hits
    }

    #[test]
    fn the_sidebar_has_a_line_for_every_page_and_ends_with_the_origin() {
        let spots = nav_spots();
        assert_eq!(spots.pages.len(), pages().len());
        assert!(spots.pages.windows(2).all(|w| w[1] >= w[0] + NAV_STEP), "none on another");
        assert!(spots.captions.iter().all(|(_, y)| !spots.pages.contains(y)));
        assert!(spots.origin >= spots.pages[pages().len() - 1] + NAV_STEP);
        // However low the window is, scrolling brings the last line into it.
        let mut v = view("General", Pointer::default());
        v.size = (MIN_W, MIN_H - 32.0);
        v.nav_scroll = f32::MAX;
        v.clamp_scroll();
        assert!(spots.origin - v.nav_scroll + NAV_H <= v.size.1);
        let mut hits = Vec::new();
        crate::ui::painter::shot::take("settings-low", v.size.0 as u32, v.size.1 as u32, |p| v.draw(p, true, &mut hits));
        assert!(hits.iter().any(|(_, h)| matches!(h, Hit::Origin)) && !hits.iter().any(|(_, h)| matches!(h, Hit::Nav(0))));
    }

    #[test]
    fn the_window_opens_whole_and_in_the_middle_of_the_screen() {
        assert_eq!(first_place((1000, 800), (0, 0, 1920, 1040)), (460, 120, 1000, 800));
        assert_eq!(first_place((1500, 1200), (0, 0, 1366, 728)), (0, 0, 1366, 728), "no larger than there is room");
    }

    #[test]
    fn what_does_nothing_now_cant_be_pressed() {
        let mut v = view("Rafiqi", Pointer::default());
        let still = |v: &View| drawn("settings-any", v).iter().any(|(_, h)| matches!(h, Hit::Toggle("rafiqi", "still", _)));
        assert!(still(&v));
        v.cfg.rafiqi.walks = false;
        assert!(!still(&v), "he isn't on the desktop");
    }

    #[test]
    fn pressing_a_city_or_a_line_says_which() {
        let mut v = view("Prayer times", Pointer::default());
        v.cfg.prayer.enabled = true;
        v.scroll = 150.0;
        let hits = drawn("settings-any", &v);
        assert!(hits.iter().any(|(_, h)| matches!(h, Hit::City(0))));
        assert!(hits.iter().any(|(_, h)| matches!(h, Hit::Type("prayer", "city"))));
        assert_eq!(v.typed_text("prayer", "city"), Some(""));
        assert_eq!(v.typed_text("prayer", "enabled"), None);
    }

    #[test]
    fn the_next_prayer_is_never_the_sunrise() {
        let t = Times { fajr: 300, sunrise: 390, dhuhr: 720, asr: 900, maghrib: 1020, isha: 1100 };
        assert_eq!([next_of(&t, 0), next_of(&t, 300), next_of(&t, 1050), next_of(&t, 1200)], [0, 2, 5, 0]);
        assert_eq!([hour(300), hour(725), hour(1020), hour(5)], ["5:00", "12:05", "5:00", "12:05"]);
    }

    #[test]
    fn minutes_are_said_in_words_and_none_is_off() {
        assert_eq!(value_words(0.0, 10.0, MINUTES), "Off");
        assert_eq!(value_words(25.0, 5.0, MINUTES), "25 min");
        assert_eq!(value_words(0.0, 5.0, "%"), "0%");
    }

    #[test]
    fn every_page_draws_inside_the_window() {
        for page in pages() {
            let hits = drawn("settings-any", &view(page.title, Pointer::default()));
            assert!(hits.iter().any(|(_, h)| !matches!(h, Hit::Nav(_) | Hit::Origin)), "{}", page.title);
            for (r, h) in &hits {
                assert!(r.x >= 0.0 && r.x + r.w <= W && r.y + r.h > 0.0, "{}: {h:?} at {r:?}", page.title);
            }
        }
    }

    #[test]
    fn a_change_that_was_not_saved_says_why() {
        assert!(why_unsaved(&SaveError::Disk("denied".into())).contains("folder"));
        assert!(why_unsaved(&SaveError::Refused("bad".into())).contains("config.toml"));
        let mut v = view("General", Pointer::default());
        v.unsaved = Some("Not saved. Rafiqi can't write to its folder: C:\\Program Files\\Rafiqi\\data".into());
        crate::ui::painter::shot::take("settings-unsaved", 900, 300, |p| v.draw(p, true, &mut Vec::new()));
    }

    #[test]
    fn a_flipped_switch_slides_from_its_old_side() {
        let mut v = view("General", Pointer::default());
        v.flip = Some(("general", "start_with_windows", true, Instant::now()));
        assert!(v.slid("general", "start_with_windows", true) < 0.2, "just flipped: still near off");
        assert_eq!(v.slid("general", "other", true), 1.0, "other switches stay put");
        assert_eq!(v.slid("general", "start_with_windows", false), 0.0, "the change did not take: no slide");
        v.flip = Some(("general", "start_with_windows", false, Instant::now() - Duration::from_secs(1)));
        assert_eq!(v.slid("general", "start_with_windows", false), 0.0, "settled off");
    }

    #[test]
    fn a_switch_flips_from_anywhere_on_its_row() {
        let hits = drawn("settings-general", &view("General", Pointer::default()));
        let (r, _) = hits.iter().find(|(_, h)| matches!(h, Hit::Toggle("general", "start_with_windows", _))).expect("switch row");
        assert!(r.w > W - SIDEBAR_W - 2.0 * PAD - 1.0 && r.h >= ROW_H, "{r:?}");
    }

    /// Run with NP_SHOTS set to look at them.
    /// Long and non-Latin text in the Settings window. Run alone with NP_SHOTS
    /// set: it changes the app's language while it draws.
    #[test]
    #[ignore]
    fn picture_settings_languages() {
        use crate::i18n::{Lang, set};
        for (lang, name) in [(Lang::Ja, "ja"), (Lang::Hi, "hi"), (Lang::De, "de"), (Lang::Ru, "ru"), (Lang::ZhCn, "zh"), (Lang::Ko, "ko"), (Lang::Es, "es"), (Lang::Ar, "ar")] {
            set(lang);
            drawn(&format!("settings-taskbar-{name}"), &view("Taskbar", Pointer::default()));
        }
        set(Lang::En);
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_settings_voice() {
        let mut v = view("Voice commands", Pointer::default());
        drawn("settings-voice", &v);
        // The commands' card with the actions open.
        ACTIONS_SHOWN.store(true, Ordering::Relaxed);
        v.scroll = 100_000.0;
        v.clamp_scroll();
        v.scroll -= 60.0;
        drawn("settings-voice-commands", &v);
        ACTIONS_SHOWN.store(false, Ordering::Relaxed);
        v.scroll = 480.0;
        drawn("settings-voice-end", &v);
        crate::i18n::set(crate::i18n::Lang::Ar);
        ACTIONS_SHOWN.store(true, Ordering::Relaxed);
        v.scroll = 700.0;
        drawn("settings-voice-ar", &v);
        // Long words, and words without spaces.
        use crate::i18n::Lang;
        for (lang, name) in [(Lang::De, "de"), (Lang::Ru, "ru"), (Lang::Ja, "ja"), (Lang::Fr, "fr"), (Lang::Hi, "hi"), (Lang::Vi, "vi")] {
            crate::i18n::set(lang);
            v.scroll = 0.0;
            drawn(&format!("settings-voice-{name}"), &v);
            for kind in 0..KINDS.len() {
                ACTION_KIND.store(kind, Ordering::Relaxed);
                v.scroll = 740.0;
                drawn(&format!("settings-voice-{name}-{kind}"), &v);
            }
            ACTION_KIND.store(0, Ordering::Relaxed);
        }
        crate::i18n::set(Lang::Ar);
        drawn("settings-calendar-ar", &view("Calendar", Pointer::default()));
        drawn("settings-appearance-ar", &view("Appearance", Pointer::default()));
        ACTIONS_SHOWN.store(false, Ordering::Relaxed);
        crate::i18n::set(crate::i18n::Lang::En);
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_themes() {
        let mut v = view("Appearance", Pointer::default());
        drawn("themes", &v);
        // The island's own colours under a pale and a bright dark theme.
        for name in ["snow", "sakura", "neon"] {
            v.cfg.theme = name.into();
            let theme = v.cfg.active_theme().clone();
            let t = theme.tint;
            crate::ui::painter::shot::take(&format!("theme-{name}"), 420, 150, |p| {
                p.theme = &*Box::leak(Box::new(theme.clone()));
                p.round_rect(RectF { x: 0.0, y: 0.0, w: 420.0, h: 150.0 }, 0.0, Rgba(t.0, t.1, t.2, 0xFF));
                let st = TextStyle { size: 16.0, color: theme.text, ..TextStyle::default() };
                p.text(name, RectF { x: 20.0, y: 16.0, w: 380.0, h: 22.0 }, &st);
                p.text("العنوان الفرعي · Subtitle", RectF { x: 20.0, y: 44.0, w: 380.0, h: 20.0 }, &TextStyle { size: 12.0, color: theme.subtext, ..st });
                p.progress(RectF { x: 20.0, y: 80.0, w: 380.0, h: 6.0 }, 0.6, theme.accent);
                p.circle(36.0, 115.0, 14.0, theme.accent);
            });
        }
    }

    /// Rafiqi's own pages, whole, in English and in Arabic.
    #[test]
    #[ignore = "pictures to look at"]
    fn picture_settings_companion() {
        // Reading his picture needs COM.
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        for (lang, name) in [(crate::i18n::Lang::En, "en"), (crate::i18n::Lang::De, "de"), (crate::i18n::Lang::Ar, "ar")] {
            crate::i18n::set(lang);
            for (title, page) in [("Rafiqi", "rafiqi"), ("Prayer times", "prayer"), ("Verses and azkar", "azkar"), ("Reminders and focus", "focus")] {
                let mut v = view(title, Pointer::default());
                v.figure = custom::portrait(FIGURE_PX);
                v.cfg.dhikr.enabled = true;
                v.cfg.rafiqi.water_every = 60;
                v.cfg.taskbar.enabled = true;
                v.cfg.prayer = config::PrayerCfg { enabled: true, city: "Cairo".into(), country: "Egypt".into(), adhan_sound: r"C:\Sounds\adhan.mp3".into(), ..Default::default() };
                v.today = Some((Times { fajr: 317, sunrise: 410, dhuhr: 716, asr: 887, maghrib: 1023, isha: 1106 }, "١٩ رجب ١٤٤٨".into()));
                drawn(&format!("companion-{page}-{name}"), &v);
                v.scroll = f32::MAX;
                v.clamp_scroll();
                if page == "prayer" {
                    v.typing = Some(("prayer", "city", Field::typed("Cairo")));
                    v.scroll -= 330.0;
                }
                drawn(&format!("companion-{page}-{name}-end"), &v);
            }
        }
        let mut off = view("Rafiqi", Pointer::default());
        off.cfg.rafiqi.walks = false;
        drawn("companion-off-ar", &off);
        crate::i18n::set(crate::i18n::Lang::En);
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_settings_about() {
        drawn("settings-about", &view("Data & about", Pointer::default()));
        backup::pretend_chosen(&std::env::temp_dir().join("no-such-folder"));
        crate::i18n::set(crate::i18n::Lang::De);
        let mut narrow = view("Data & about", Pointer::default());
        narrow.size = (MIN_W, MIN_H - 32.0);
        crate::ui::painter::shot::take("settings-backup-narrow", MIN_W as u32, (MIN_H - 32.0) as u32, |p| narrow.draw(p, true, &mut Vec::new()));
        crate::i18n::set(crate::i18n::Lang::En);
        backup::forget();
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_settings_ai() {
        let mut v = view("AI", Pointer::default());
        v.cfg.ai.hidden = vec!["poe".into(), "kimi".into()];
        v.cfg.ai.apps = vec![
            config::AiApp { name: "Claude".into(), target: r"shell:AppsFolder\Claude_pzs8sxrjxfjjc!Claude".into() },
            config::AiApp { name: "Phind".into(), target: "https://www.phind.com/".into() },
        ];
        v.apps_said = Some("The clipboard has no link or program path.");
        drawn("settings-ai", &v);
        v.scroll = f32::MAX;
        v.clamp_scroll();
        drawn("settings-ai-end", &v);
        let mut m = view("Music", Pointer::default());
        m.cfg.music.player = "Spotify.exe".into();
        drawn("settings-music", &m);
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn picture_settings() {
        let at = |x: f32, y: f32| Pointer { at: Some((x, y)), down: false };
        drawn("settings-general", &view("General", at(600.0, 140.0)));
        let mut language = view("General", at(560.0, 560.0));
        language.scroll = f32::MAX;
        language.clamp_scroll();
        drawn("settings-language", &language);
        drawn("settings-appearance", &view("Appearance", at(120.0, 98.0)));
        drawn("settings-taskbar", &view("Taskbar", Pointer { at: Some((697.0, 282.0)), down: true }));
        drawn("settings-tabs", &view("Tabs", at(780.0, 190.0)));
        drawn("settings-data", &view("Data & about", at(330.0, 205.0)));
        drawn("settings-calendar", &view("Calendar", Pointer::default()));
        let mut narrow = view("Taskbar", at(330.0, 210.0));
        narrow.size = (MIN_W, MIN_H - 32.0);
        let mut hits = Vec::new();
        crate::ui::painter::shot::take("settings-narrow", MIN_W as u32, (MIN_H - 32.0) as u32, |p| narrow.draw(p, true, &mut hits));
    }

    #[test]
    fn buttons_that_dont_fit_go_on_the_next_line() {
        let labels = ["Check for updates", "Project page", "YouTube", "Based on PixelPerch"];
        assert_eq!(button_rows(&labels, 900.0), [0, 0, 0, 0]);
        assert_eq!(button_rows(&labels, 460.0), [0, 0, 0, 1]);
        assert_eq!(button_rows(&labels, 10.0), [0, 1, 2, 3], "one a line at worst, never an empty line");
    }

    #[test]
    fn rows_of_a_card_touch_and_cards_stand_apart() {
        let (ys, total) = stack(&[50.0, 64.0, 50.0, 120.0], &[0..2, 2..3, 3..4], &[]);
        assert_eq!(ys, [0.0, 50.0, 114.0 + CARD_GAP, 164.0 + 2.0 * CARD_GAP]);
        assert_eq!(total, 284.0 + 2.0 * CARD_GAP);
        assert_eq!(stack(&[], &[], &[]), (vec![], 0.0));
        let (ys, total) = stack(&[50.0, 50.0], &[0..1, 1..2], &[false, true]);
        assert_eq!((ys[1], total), (50.0 + CARD_GAP + HEAD_H, 100.0 + CARD_GAP + HEAD_H), "words over a card need room");
    }

    #[test]
    fn the_pointer_is_over_the_topmost_thing() {
        let a = RectF { x: 0.0, y: 0.0, w: 100.0, h: 40.0 };
        let b = RectF { x: 60.0, y: 10.0, w: 20.0, h: 20.0 };
        let hits = [(a, Hit::Nav(0)), (b, Hit::OpenData)];
        assert_eq!(under(&hits, Some((70.0, 20.0))), Some(b));
        assert_eq!(under(&hits, Some((10.0, 20.0))), Some(a));
        assert_eq!(under(&hits, Some((10.0, 50.0))), None);
        assert_eq!(under(&hits, None), None);
    }
}
