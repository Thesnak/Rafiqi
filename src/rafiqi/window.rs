//! Rafiqi's own small window under the island, on the UI thread. It never
//! takes the focus, clicks pass through where he isn't drawn, and it is there
//! (with its timer and pictures) only while he is.

use std::cell::RefCell;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WM_CAPTURECHANGED,
    WM_LBUTTONDOWN, WM_MOUSEMOVE,
    CreateWindowExW, DefWindowProcW, DestroyWindow, IDC_HAND, KillTimer, LoadCursorW, RegisterClassExW, SW_SHOWNOACTIVATE, SetTimer,
    ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WM_LBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, Result, w};

use super::art::{CELEBRATE, IDLE, TALK, WAVE};
use super::custom::{self, Picture};
use super::{Act, HEIGHT, LEAVE_MS, Move, canvas, placed, pose, shown};
use crate::config::data_dir;
use crate::kept;
use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::popups::PopupKind;
use crate::render::image::decode_pixels;

const CLASS: PCWSTR = w!("RafiqiRafiqi");
const TICK_MS: u32 = 30;
/// Pointer travel before a press is a drag and not a click, in pixels.
const DRAG_PX: i32 = 5;
/// Where the user dragged him, kept in `data\`.
const PLACE: &str = "rafiqi.json";

/// The button held on him.
#[derive(Clone, Copy)]
struct Press {
    cursor: POINT,
    at: (i32, i32),
    dragged: bool,
}

fn screens() -> (i32, i32, i32, i32) {
    unsafe {
        let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        (x, y, x + GetSystemMetrics(SM_CXVIRTUALSCREEN), y + GetSystemMetrics(SM_CYVIRTUALSCREEN))
    }
}

pub(super) fn cursor() -> POINT {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    p
}

struct Rafiqi {
    hwnd: HWND,
    tx: EventSender,
    /// The popup he came for.
    popup: PopupKind,
    act: Act,
    since: u64,
    leaving: Option<u64>,
    /// The middle of his window's top edge, in pixels.
    at: (i32, i32),
    /// Where that is under the island, and how far from there he was put.
    anchor: (i32, i32),
    offset: (i32, i32),
    press: Option<Press>,
    /// Told to leave while held: he goes once let go.
    go_after: bool,
    size: (u32, u32),
    idle: Vec<Picture>,
    moving: Vec<Picture>,
    talk: Vec<Picture>,
    /// What is on screen now, not to draw it again.
    drawn: Option<(Move, usize, u32, (i32, i32))>,
}

thread_local! {
    static HIM: RefCell<Option<Rafiqi>> = const { RefCell::new(None) };
}

pub(super) fn now() -> u64 {
    unsafe { GetTickCount64() }
}

fn load(files: &[&[u8]], height: u32) -> Result<Vec<Picture>> {
    // `decode_pixels` bounds the longer side, and he is taller than wide.
    files.iter().map(|f| decode_pixels(f, height).map(|(w, h, px)| ((w, h), px))).collect()
}

/// The frames of one movement: from the user's picture of it, else from the
/// one of him standing (to stay one character), else the built-in ones.
fn pictures(movement: Move, pose: &str, built_in: &[&[u8]], height: u32) -> Result<Vec<Picture>> {
    match custom::movement(pose, movement, height) {
        // His window is no taller, also when he jumps.
        Some(own) => Ok(own.into_iter().map(|f| if f.0.0.max(f.0.1) > height { custom::fit(&f, height) } else { f }).collect()),
        None => load(built_in, height),
    }
}

fn create() -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_HAND)?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        // A second registration fails, and the first still stands.
        RegisterClassExW(&wc);
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            CLASS,
            w!("Rafiqi"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance.into()),
            None,
        )
    }
}

fn arrive(popup: &PopupKind, act: Act, at: (i32, i32), scale: f32, tx: &EventSender) -> Result<Rafiqi> {
    let height = (HEIGHT * scale).round().max(1.0) as u32;
    let (movement, pose, first): (_, _, &[&[u8]]) = match act {
        Act::Greet => (Move::Wave, "wave", &WAVE),
        Act::Cheer => (Move::Celebrate, "celebrate", &CELEBRATE),
    };
    let idle = pictures(Move::Idle, "idle", &IDLE, height)?;
    let moving = pictures(movement, pose, first, height)?;
    let talk = pictures(Move::Talk, "talk", &TALK, height)?;
    let width = idle.iter().chain(&moving).chain(&talk).map(|p| p.0.0).max().unwrap_or(1);
    let offset: (i32, i32) = kept::load(&data_dir().join(PLACE));
    let size = (width, height);
    Ok(Rafiqi {
        hwnd: create()?,
        tx: tx.clone(),
        popup: popup.clone(),
        act,
        since: now(),
        leaving: None,
        at: placed(at, offset, size, screens()),
        anchor: at,
        offset,
        press: None,
        go_after: false,
        size,
        idle,
        moving,
        talk,
        drawn: None,
    })
}

/// Brings him (or keeps him) for `popup`, the middle of his top at `at`.
pub fn show(popup: &PopupKind, act: Act, at: (i32, i32), scale: f32, tx: &EventSender) {
    let here = HIM.with_borrow_mut(|him| match him {
        Some(r) if r.popup == *popup && r.leaving.is_none() => {
            r.anchor = at;
            r.go_after = false;
            if r.press.is_none() {
                r.at = placed(at, r.offset, r.size, screens());
            }
            true
        }
        _ => false,
    });
    if here {
        return;
    }
    remove();
    match arrive(popup, act, at, scale, tx) {
        Ok(mut r) => {
            r.paint();
            unsafe {
                let _ = ShowWindow(r.hwnd, SW_SHOWNOACTIVATE);
                SetTimer(Some(r.hwnd), 1, TICK_MS, None);
            }
            HIM.set(Some(r));
        }
        Err(e) => log::debug(&format!("rafiqi: {e}")),
    }
}

/// Sends him back up; he is gone when he has left.
pub fn hide() {
    HIM.with_borrow_mut(|him| {
        if let Some(r) = him
            && r.leaving.is_none()
        {
            if r.press.is_some() {
                r.go_after = true;
            } else {
                r.leaving = Some(now());
            }
        }
    });
}

/// Whether he is under the island now.
pub fn is_here() -> bool {
    HIM.with_borrow(|him| him.is_some())
}

fn remove() {
    // Out of the cell first: destroying a window sends it messages.
    if let Some(r) = HIM.take() {
        unsafe {
            let _ = KillTimer(Some(r.hwnd), 1);
            let _ = DestroyWindow(r.hwnd);
        }
    }
}

impl Rafiqi {
    fn paint(&mut self) {
        let t = now();
        let ms = t - self.since;
        let (movement, frame) = pose(self.act, ms);
        let part = shown(ms, self.leaving.map(|l| t - l));
        let key = (movement, frame, (part * 1000.0) as u32, self.at);
        if self.drawn == Some(key) {
            return;
        }
        let pictures = match movement {
            Move::Idle => &self.idle,
            Move::Wave | Move::Celebrate => &self.moving,
            Move::Talk => &self.talk,
        };
        let Some((size, px)) = pictures.get(frame % pictures.len().max(1)) else { return };
        let pixels = canvas(*size, px, self.size, part);
        let origin = POINT { x: self.at.0 - self.size.0 as i32 / 2, y: self.at.1 };
        match put(self.hwnd, origin, self.size, &pixels) {
            Ok(()) => self.drawn = Some(key),
            Err(e) => log::debug(&format!("rafiqi draw: {e}")),
        }
    }
}

/// Shows premultiplied BGRA pixels as the whole window.
pub(super) fn put(hwnd: HWND, origin: POINT, (w, h): (u32, u32), pixels: &[u8]) -> Result<()> {
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                // Top-down.
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        let bmp = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(b) => b,
            Err(e) => {
                let _ = DeleteDC(dc);
                return Err(e);
            }
        };
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u8>(), pixels.len());
        let old = SelectObject(dc, bmp.into());
        let size = SIZE { cx: w as i32, cy: h as i32 };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let done = UpdateLayeredWindow(hwnd, None, Some(&origin), Some(&size), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        SelectObject(dc, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        done
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            let gone = HIM.with_borrow_mut(|him| {
                let Some(r) = him else { return false };
                if r.leaving.is_some_and(|l| now() - l >= LEAVE_MS) {
                    return true;
                }
                r.paint();
                false
            });
            if gone {
                remove();
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            HIM.with_borrow_mut(|him| {
                if let Some(r) = him {
                    r.press = Some(Press { cursor: cursor(), at: r.at, dragged: false });
                }
            });
            // Outside the borrow: capturing sends messages.
            unsafe { SetCapture(hwnd) };
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            HIM.with_borrow_mut(|him| {
                let Some(r) = him else { return };
                let Some(mut press) = r.press else { return };
                let now = cursor();
                let (dx, dy) = (now.x - press.cursor.x, now.y - press.cursor.y);
                press.dragged |= dx.abs() > DRAG_PX || dy.abs() > DRAG_PX;
                r.press = Some(press);
                if press.dragged {
                    r.at = placed(press.at, (dx, dy), r.size, screens());
                    r.paint();
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let done = HIM.with_borrow_mut(|him| {
                let r = him.as_mut()?;
                let press = r.press.take()?;
                if press.dragged {
                    r.offset = (r.at.0 - r.anchor.0, r.at.1 - r.anchor.1);
                    if let Err(e) = kept::save(&data_dir().join(PLACE), &r.offset) {
                        log::debug(&format!("keeping his place failed: {e}"));
                    }
                }
                if r.go_after {
                    r.leaving = Some(now());
                }
                Some((press.dragged, r.tx.clone()))
            });
            unsafe {
                let _ = ReleaseCapture();
            }
            if let Some((false, tx)) = done {
                tx.send(AppEvent::RafiqiClicked);
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            // Lost to something else: the press is over.
            HIM.with_borrow_mut(|him| {
                if let Some(r) = him
                    && r.press.take().is_some()
                    && r.go_after
                {
                    r.leaving = Some(now());
                }
            });
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetWindowRect, IsWindowVisible, MSG, PM_REMOVE, PeekMessageW};

    fn pump(ms: u64) {
        let end = now() + ms;
        let mut msg = MSG::default();
        while now() < end {
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&msg) };
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// Shows him for two seconds on the real screen.
    #[test]
    #[ignore = "opens a window"]
    fn live_he_comes_and_goes() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let (tx, _rx) = EventSender::new(HWND::default());
        show(&PopupKind::Prayer(crate::prayer::Kind::Evening), Act::Greet, (600, 80), 1.0, &tx);
        pump(1500);
        let hwnd = HIM.with_borrow(|h| h.as_ref().map(|r| r.hwnd)).expect("he is there");
        let mut r = RECT::default();
        unsafe {
            assert!(IsWindowVisible(hwnd).as_bool());
            GetWindowRect(hwnd, &mut r).unwrap();
        }
        assert_eq!(r.bottom - r.top, HEIGHT as i32);
        assert!(HIM.with_borrow(|h| h.as_ref().unwrap().drawn.is_some()), "something was drawn");
        hide();
        pump(500);
        assert!(HIM.with_borrow(|h| h.is_none()), "gone once he has left");
    }
}
