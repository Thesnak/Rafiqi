//! Rafiqi on the desktop: he walks along the bottom of the screen, and has a
//! house there behind all windows. Two windows on the UI thread, and one timer
//! that is slow while he rests. Neither takes the focus, and where nothing is
//! drawn, clicks pass through. Where he goes is decided in `walk.rs`.

use std::cell::RefCell;
use std::sync::Once;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS, CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET,
    DIB_RGB_COLORS, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, FW_SEMIBOLD, GdiFlush,
    MONITOR_DEFAULTTONEAREST, MonitorFromPoint, OUT_DEFAULT_PRECIS, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow, HWND_BOTTOM, IDC_HAND, KillTimer, LoadCursorW,
    MF_SEPARATOR, MF_STRING, RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetTimer,
    SetWindowPos, ShowWindow, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_CAPTURECHANGED, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

use super::custom::{self, Picture};
use super::walk::{Doing, Ground, Place, Walker, Ways};
use super::window::{self, cursor, now, put};
use super::{Move, art};
use crate::config::{RafiqiCfg, data_dir};
use crate::events::{AppEvent, EventSender};
use crate::i18n::tr;
use crate::kept;
use crate::layout::RectI;
use crate::log;
use crate::monitors;
use crate::render::image::decode_pixels;
use crate::window::tray::TrayCommand;

const CLASS: PCWSTR = w!("RafiqiDesktop");
/// How tall he stands, and how wide his house is, in DIPs at 100 %.
const HEIGHT: f32 = 130.0;
const HOUSE_W: f32 = 340.0;
/// How fast he walks at 100 %, in DIPs a second.
const SPEED: f32 = 42.0;
/// A frame of walking, and of what he does sitting.
const STEP_MS: u64 = 110;
const REST_MS: u64 = 700;
/// Pointer travel before a press is a drag and not a click, in pixels.
const DRAG_PX: i32 = 5;
/// The wheel over him changes his size by this much a notch, and the new
/// size counts once the wheel has been still for a moment.
const NOTCH: f32 = 10.0;
const WHEEL_MS: u32 = 400;
const TIMER_WHEEL: usize = 2;
/// How often the screen under him is asked for again.
const LOOK_MS: u64 = 2000;
/// Where the user put the house, kept in `data\`.
const HOUSE_PLACE: &str = "rafiqi-house.json";
/// In the picture of the house: where the door is, how tall he is inside, and
/// where he is there (the middle of his feet), as parts of it.
const DOOR: f32 = 0.45;
const INSIDE: f32 = 0.26;
const SOFA: (f32, f32) = (0.42, 0.88);
const OFFICE: (f32, f32) = (0.69, 0.53);
const KITCHEN: (f32, f32) = (0.68, 0.88);
const BED: (f32, f32) = (0.37, 0.52);

static HELLO: Once = Once::new();

#[derive(Clone, Copy)]
struct Press {
    cursor: POINT,
    /// Where the window's anchor was then.
    at: (f32, f32),
    dragged: bool,
}

struct Set {
    stand: Vec<Picture>,
    walk: Vec<Picture>,
    read: Vec<Picture>,
    work: Vec<Picture>,
    wave: Vec<Picture>,
    cheer: Vec<Picture>,
}

struct House {
    hwnd: HWND,
    /// Its left top corner, in pixels, and whether the user put it there.
    at: (i32, i32),
    placed: bool,
    scale: f32,
    picture: Picture,
    /// Him in it: sitting, and standing.
    sitting: Picture,
    standing: Picture,
    press: Option<Press>,
    drawn: Option<(Option<Place>, String, (i32, i32))>,
}

/// Which picture of him is on screen, where, and what is written above it.
type Drawn = (Doing, usize, bool, (i32, i32), String);

struct Desk {
    hwnd: HWND,
    tx: EventSender,
    cfg: RafiqiCfg,
    /// The user's pictures he was made from.
    look: custom::Look,
    walker: Walker,
    set: Set,
    house: Option<House>,
    /// The screen he is on, without the bars along its edges.
    area: RectI,
    /// All of them, without theirs.
    screens: Vec<RectI>,
    scale: f32,
    /// What the wheel has added to his size.
    wheel: f32,
    last: u64,
    looked: u64,
    press: Option<Press>,
    drawn: Option<Drawn>,
    visible: bool,
}

thread_local! {
    static DESK: RefCell<Option<Desk>> = const { RefCell::new(None) };
}

/// The user's pictures may have changed, or were cut just now (`cut`): then he is
/// made anew from them.
pub fn look_again(cut: bool) {
    let Some((cfg, show, tx)) = DESK.with_borrow_mut(|d| {
        let d = d.as_mut()?;
        if cut {
            // Same pictures, but there is more to show of them.
            d.look = Default::default();
        }
        Some((d.cfg.clone(), d.visible, d.tx.clone()))
    }) else {
        return;
    };
    sync(&cfg, show, &tx);
}

/// Brings him to the desktop, or takes him from it, as the settings say.
/// `show` is false while a game or film fills the screen.
pub fn sync(cfg: &RafiqiCfg, show: bool, tx: &EventSender) {
    super::call_them(&cfg.name);
    custom::prepare_later(tx);
    if !cfg.walks {
        return remove();
    }
    let look = custom::look();
    let same = DESK.with_borrow(|d| d.as_ref().is_some_and(|d| d.cfg == *cfg && d.look == look));
    if !same {
        let before = DESK.with_borrow(|d| d.as_ref().map(|d| d.walker.clone()));
        remove();
        match Desk::new(cfg, tx) {
            Ok(mut d) => {
                if let Some(w) = before {
                    d.walker = w;
                    if d.walker.doing == Doing::Held {
                        // The hand held the window that is gone.
                        d.walker.let_go(now());
                    }
                    d.walker.ways = ways(cfg);
                }
                d.walker.still = cfg.still;
                DESK.set(Some(d));
            }
            Err(e) => return log::debug(&format!("rafiqi on the desktop: {e}")),
        }
    }
    let windows = DESK.with_borrow_mut(|d| {
        let d = d.as_mut()?;
        if d.visible == show {
            return None;
        }
        d.visible = show;
        d.last = now();
        d.drawn = None;
        Some((d.hwnd, d.house.as_ref().map(|h| h.hwnd)))
    });
    // Outside the borrow: showing a window sends it messages.
    if let Some((him, house)) = windows {
        unsafe {
            if show {
                SetTimer(Some(him), 1, 33, None);
            } else {
                let _ = KillTimer(Some(him), 1);
            }
            for hwnd in house.into_iter().chain([him]) {
                let _ = ShowWindow(hwnd, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
            if show && let Some(h) = house {
                to_back(h);
            }
            if show && !cfg.on_top {
                to_back(him);
            }
        }
        if show && cfg.greets && !cfg!(test) {
            HELLO.call_once(|| tx.send(AppEvent::Summon(crate::prayer::Kind::Hello)));
        }
        tick();
    }
}

fn ways(cfg: &RafiqiCfg) -> Ways {
    Ways { activity: cfg.activity, visits_home: cfg.visits_home, focus: cfg.focus_minutes.clamp(1, 240), rest: cfg.break_minutes.clamp(1, 120) }
}

/// Behind every other window.
fn to_back(hwnd: HWND) {
    let _ = unsafe { SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
}

/// Whether the user is in a focus session, or he is asleep: then no small
/// reminders.
pub fn is_busy() -> bool {
    DESK.with_borrow(|d| d.as_ref().is_some_and(|d| d.walker.asleep.is_some() || d.walker.session.is_some_and(|s| s.working)))
}

/// He goes to bed for so long, if he may go home by himself.
pub fn sleep(ms: u64) {
    DESK.with_borrow_mut(|d| {
        if let Some(d) = d.as_mut().filter(|d| d.cfg.visits_home && d.house.is_some()) {
            d.walker.sleep(now(), now() + ms);
        }
    });
}

pub fn remove() {
    // Out of the cell first: destroying a window sends it messages.
    if let Some(d) = DESK.take() {
        unsafe {
            let _ = KillTimer(Some(d.hwnd), 1);
            let _ = DestroyWindow(d.hwnd);
            if let Some(h) = d.house {
                let _ = DestroyWindow(h.hwnd);
            }
        }
    }
}

fn create(on_top: bool) -> Result<HWND> {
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
        let mut ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED;
        if on_top {
            ex |= WS_EX_TOPMOST;
        }
        CreateWindowExW(ex, CLASS, w!("Rafiqi"), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance.into()), None)
    }
}

/// The screen at `p`: its work area and scale.
fn screen_at(p: POINT) -> Option<(RectI, f32)> {
    let info = monitors::info_for(unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST) })?;
    Some((monitors::work_area(info.rect).unwrap_or(info.rect), info.scale))
}

/// `pic` with its longer side `factor` times as long.
fn sized(pic: &Picture, factor: f32) -> Picture {
    custom::fit(pic, ((pic.0.0.max(pic.0.1) as f32 * factor).round() as u32).max(1))
}

/// The built-in frames, all at the scale at which he stands `height` tall.
fn built_in(files: &[&[u8]], height: u32) -> Result<Vec<Picture>> {
    let factor = height as f32 / art::STANDS as f32;
    files.iter().map(|f| decode_pixels(f, 4096).map(|(w, h, px)| sized(&((w, h), px), factor))).collect()
}

fn load(height: u32) -> Result<Set> {
    let own = |pose, movement| custom::movement(pose, movement, height);
    Ok(match own("idle", Move::Idle) {
        Some(stand) => {
            // One picture only: he hops along.
            let of = |pose, movement| own(pose, movement).unwrap_or_else(|| stand.clone());
            let (walk, read, work) = (of("walk", Move::Talk), of("read", Move::Idle), of("desk", Move::Idle));
            let (wave, cheer) = (of("wave", Move::Wave), of("celebrate", Move::Celebrate));
            Set { stand, walk, read, work, wave, cheer }
        }
        None => Set {
            stand: built_in(&art::IDLE, height)?,
            walk: built_in(&art::WALK, height)?,
            read: built_in(&art::READ, height)?,
            work: built_in(&art::DESK, height)?,
            wave: built_in(&art::WAVE, height)?,
            cheer: built_in(&art::CELEBRATE, height)?,
        },
    })
}

/// Lays `pic` over `under`, its left top corner at `at`. Both premultiplied.
pub fn over(under: &mut Picture, pic: &Picture, at: (i32, i32)) {
    let ((uw, uh), ((w, h), px)) = (under.0, pic);
    for y in 0..*h as i32 {
        for x in 0..*w as i32 {
            let (ux, uy) = (x + at.0, y + at.1);
            if ux < 0 || uy < 0 || ux >= uw as i32 || uy >= uh as i32 {
                continue;
            }
            let from = ((y as u32 * w + x as u32) * 4) as usize;
            let to = ((uy as u32 * uw + ux as u32) * 4) as usize;
            let rest = 255 - u32::from(px[from + 3]);
            for c in 0..4 {
                under.1[to + c] = (u32::from(px[from + c]) + u32::from(under.1[to + c]) * rest / 255).min(255) as u8;
            }
        }
    }
}

/// The same picture, looking the other way.
pub fn mirrored(((w, h), px): &Picture) -> Picture {
    let mut out = Vec::with_capacity(px.len());
    for row in px.chunks_exact((*w * 4) as usize) {
        out.extend(row.rchunks_exact(4).flatten());
    }
    ((*w, *h), out)
}

/// Cuts the corners round.
fn rounded(((w, h), px): &mut Picture, r: f32) {
    for y in 0..*h {
        for x in 0..*w {
            let dx = (r - x as f32 - 0.5).max(x as f32 + 0.5 - (*w as f32 - r)).max(0.0);
            let dy = (r - y as f32 - 0.5).max(y as f32 + 0.5 - (*h as f32 - r)).max(0.0);
            let keep = (r + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0);
            if keep < 1.0 {
                let at = ((y * *w + x) * 4) as usize;
                px[at..at + 4].iter_mut().for_each(|c| *c = (f32::from(*c) * keep) as u8);
            }
        }
    }
}

/// A dark pill with `text` in it.
fn badge(text: &str, scale: f32) -> Result<Picture> {
    let (w, h) = ((62.0 * scale) as i32, (22.0 * scale) as i32);
    let mut px = vec![0u8; (w * h * 4) as usize];
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                // Top-down.
                biHeight: -h,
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
        let old = SelectObject(dc, bmp.into());
        let font = CreateFontW(
            -(14.0 * scale) as i32, 0, 0, 0, FW_SEMIBOLD.0 as i32, 0, 0, 0,
            DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI"),
        );
        let old_font = SelectObject(dc, font.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, windows::Win32::Foundation::COLORREF(0x00FF_FFFF));
        let mut words: Vec<u16> = text.encode_utf16().collect();
        let mut r = RECT { left: 0, top: 0, right: w, bottom: h };
        DrawTextW(dc, &mut words, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        let _ = GdiFlush();
        std::ptr::copy_nonoverlapping(bits.cast::<u8>(), px.as_mut_ptr(), px.len());
        SelectObject(dc, old_font);
        SelectObject(dc, old);
        let _ = DeleteObject(font.into());
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
    }
    // GDI leaves no alpha: white words on black become white words on the pill.
    for p in px.chunks_exact_mut(4) {
        let lit = u32::from(p[1]);
        let mix = |c: u32| (c + (255 - c) * lit / 255) as u8;
        p.copy_from_slice(&[mix(26), mix(32), mix(18), 0xFF]);
    }
    let mut pic = ((w as u32, h as u32), px);
    rounded(&mut pic, h as f32 / 2.0);
    Ok(pic)
}

/// What is left of a session, as minutes and seconds.
pub fn clock(ms: u64) -> String {
    let s = ms.div_ceil(1000);
    format!("{}:{:02}", s / 60, s % 60)
}

/// `pic` with `above` over the middle of it.
fn under_badge(pic: &Picture, above: &Picture, gap: u32) -> Picture {
    let (w, top) = (pic.0.0.max(above.0.0), above.0.1 + gap);
    let mut out = ((w, pic.0.1 + top), vec![0u8; (w * (pic.0.1 + top) * 4) as usize]);
    over(&mut out, pic, (((w - pic.0.0) / 2) as i32, top as i32));
    over(&mut out, above, (((w - above.0.0) / 2) as i32, 0));
    out
}

/// Kept wholly inside `area`.
fn inside(at: (i32, i32), (w, h): (u32, u32), area: RectI) -> (i32, i32) {
    (at.0.min(area.right - w as i32).max(area.left), at.1.min(area.bottom - h as i32).max(area.top))
}

/// The screen that goes on where `from` ends, on its left or its right.
pub fn beside(screens: &[RectI], from: RectI, left: bool) -> Option<RectI> {
    let there = |s: &&RectI| if left { s.right <= from.left } else { s.left >= from.right };
    let far = |s: &&RectI| if left { from.left - s.right } else { s.left - from.right };
    screens.iter().filter(there).min_by_key(far).copied()
}

/// Whether he gets from one screen to the other by walking on.
fn leads(screens: &[RectI], from: RectI, to: RectI) -> bool {
    let mut at = from;
    while at != to {
        match beside(screens, at, to.left < at.left) {
            // Always nearer, so it ends.
            Some(next) if (next.left - to.left).abs() < (at.left - to.left).abs() => at = next,
            _ => return false,
        }
    }
    true
}

impl House {
    fn new(set: &Set, area: RectI, scale: f32, tall: f32) -> Result<House> {
        let (w, h, px) = decode_pixels(art::HOUSE, (HOUSE_W * scale) as u32)?;
        let mut picture = ((w, h), px);
        rounded(&mut picture, 12.0 * scale);
        let factor = h as f32 * INSIDE / tall;
        let first = |v: &[Picture]| sized(&v[0], factor);
        let kept: Option<(i32, i32)> = kept::load(&data_dir().join(HOUSE_PLACE));
        let at = match kept {
            // Its screen may be gone: then it comes to the nearest one.
            Some((x, y)) => screen_at(POINT { x: x + w as i32 / 2, y: y + h as i32 / 2 }).map(|(a, _)| inside((x, y), (w, h), a)),
            None => None,
        };
        let placed = at.is_some();
        let at = at.unwrap_or_else(|| usual((w, h), area, scale));
        Ok(House { hwnd: create(false)?, at, placed, scale, sitting: first(&set.read), standing: first(&set.stand), picture, press: None, drawn: None })
    }

    fn door(&self) -> POINT {
        POINT { x: self.at.0 + (self.picture.0.0 as f32 * DOOR) as i32, y: self.at.1 + self.picture.0.1 as i32 - 1 }
    }

    /// `home`: where he is in it, if he is.
    fn paint(&mut self, home: Option<Place>, text: &str) {
        let key = (home, text.to_owned(), self.at);
        if self.drawn.as_ref() == Some(&key) {
            return;
        }
        let mut pic = self.picture.clone();
        let ((w, h), _) = pic;
        if let Some(place) = home {
            let (him, spot) = match place {
                Place::Sofa => (&self.sitting, SOFA),
                Place::Bed => (&self.sitting, BED),
                Place::Office => (&self.standing, OFFICE),
                Place::Kitchen => (&self.standing, KITCHEN),
            };
            let at = ((spot.0 * w as f32) as i32 - him.0.0 as i32 / 2, (spot.1 * h as f32) as i32 - him.0.1 as i32);
            over(&mut pic, him, at);
        }
        if !text.is_empty()
            && let Ok(b) = badge(text, self.scale)
        {
            over(&mut pic, &b, ((w - b.0.0) as i32 / 2, (8.0 * self.scale) as i32));
        }
        match put(self.hwnd, POINT { x: self.at.0, y: self.at.1 }, pic.0, &pic.1) {
            Ok(()) => self.drawn = Some(key),
            Err(e) => log::debug(&format!("rafiqi's house: {e}")),
        }
    }
}

/// Where the house stands until the user puts it elsewhere.
fn usual((w, h): (u32, u32), area: RectI, scale: f32) -> (i32, i32) {
    (area.right - w as i32 - (48.0 * scale) as i32, area.bottom - h as i32)
}

impl Desk {
    fn new(cfg: &RafiqiCfg, tx: &EventSender) -> Result<Desk> {
        let main = monitors::enumerate().into_iter().find(|m| m.primary).ok_or_else(windows::core::Error::empty)?;
        let scale = main.scale * cfg.size.clamp(50.0, 200.0) / 100.0;
        let area = monitors::work_area(main.rect).unwrap_or(main.rect);
        let tall = HEIGHT * scale;
        let set = load(tall.round() as u32)?;
        let house = if cfg.house { Some(House::new(&set, area, main.scale * cfg.house_size.clamp(50.0, 250.0) / 100.0, tall)?) } else { None };
        let hwnd = match create(cfg.on_top) {
            Ok(h) => h,
            Err(e) => {
                if let Some(h) = house {
                    let _ = unsafe { DestroyWindow(h.hwnd) };
                }
                return Err(e);
            }
        };
        let start = house.as_ref().map_or((area.left + area.right) / 2, |h| h.door().x);
        Ok(Desk {
            hwnd,
            tx: tx.clone(),
            cfg: cfg.clone(),
            look: custom::look(),
            walker: Walker::new(start as f32, now(), ways(cfg)),
            set,
            house,
            area,
            screens: work_areas(),
            scale,
            wheel: 0.0,
            last: now(),
            looked: 0,
            press: None,
            drawn: None,
            visible: false,
        })
    }

    fn ground(&self) -> Ground {
        let half = self.set.stand[0].0.0 as f32 / 2.0;
        let door = self.house.as_ref().filter(|h| h.press.is_none()).map(House::door);
        let on = |a: &RectI, p: &POINT| (a.left..a.right).contains(&p.x) && (a.top..a.bottom + 1).contains(&p.y);
        // On another screen only if he gets there.
        let door = door.filter(|p| on(&self.area, p) || (self.cfg.screens && self.screens.iter().any(|s| on(s, p) && leads(&self.screens, self.area, *s))));
        let past = |left| self.cfg.screens && beside(&self.screens, self.area, left).is_some();
        Ground {
            left: self.area.left as f32 + half,
            right: self.area.right as f32 - half,
            past_left: past(true),
            past_right: past(false),
            door: door.map(|p| p.x as f32),
        }
    }

    /// Goes on by the time that has passed; the wait until the next look.
    fn tick(&mut self) -> u32 {
        let t = now();
        if t - self.looked >= LOOK_MS && self.press.is_none() {
            self.looked = t;
            self.screens = work_areas();
            if let Some((area, _)) = screen_at(POINT { x: self.walker.x as i32, y: self.area.bottom - 1 - self.walker.y as i32 }) {
                self.area = area;
            }
            // The dock may have taken its room meanwhile.
            if let Some(h) = self.house.as_mut().filter(|h| !h.placed && h.press.is_none())
                && let Some((area, _)) = screen_at(POINT { x: h.at.0 + h.picture.0.0 as i32 / 2, y: h.at.1 })
            {
                h.at = usual(h.picture.0, area, h.scale);
            }
        }
        let ground = self.ground();
        let speed = SPEED * self.scale * self.cfg.speed.clamp(25.0, 300.0) / 100.0;
        if let Some(minutes) = self.walker.step(t, t - self.last, ground, speed) {
            self.tx.send(AppEvent::FocusOver(minutes));
        }
        if let Some(left) = self.walker.crossed.take()
            && let Some(next) = beside(&self.screens, self.area, left)
        {
            let half = self.set.stand[0].0.0 as f32 / 2.0;
            self.walker.x = if left { next.right as f32 - half } else { next.left as f32 + half };
            self.area = next;
        }
        self.last = t;
        self.paint(t);
        self.walker.pace()
    }

    fn paint(&mut self, t: u64) {
        let text = self.walker.session.map(|s| clock(s.ends.saturating_sub(t))).unwrap_or_default();
        let home = (self.walker.doing == Doing::Home).then_some(self.walker.place);
        if let Some(h) = &mut self.house {
            h.paint(home, if home.is_some() { &text } else { "" });
        }
        let (frames, ms) = match self.walker.doing {
            Doing::Walk | Doing::GoHome => (&self.set.walk, STEP_MS),
            Doing::Read => (&self.set.read, REST_MS),
            Doing::Work => (&self.set.work, REST_MS / 2),
            Doing::Wave => (&self.set.wave, STEP_MS),
            Doing::Cheer => (&self.set.cheer, STEP_MS),
            Doing::Stand | Doing::Held | Doing::Fall | Doing::Home => (&self.set.stand, REST_MS),
        };
        // He is one: not here while he is at home or under the island.
        let here = home.is_none() && !window::is_here();
        let frame = ((t - self.walker.since) / ms) as usize % frames.len();
        let flip = self.walker.left && matches!(self.walker.doing, Doing::Walk | Doing::GoHome);
        let feet = (self.walker.x as i32, self.area.bottom - self.walker.y as i32);
        let key = (if here { self.walker.doing } else { Doing::Home }, frame, flip, feet, text);
        if self.drawn.as_ref() == Some(&key) {
            return;
        }
        let done = if here {
            let mut pic = if flip { mirrored(&frames[frame]) } else { frames[frame].clone() };
            if !key.4.is_empty()
                && let Ok(b) = badge(&key.4, self.scale)
            {
                pic = under_badge(&pic, &b, (4.0 * self.scale) as u32);
            }
            let at = POINT { x: feet.0 - pic.0.0 as i32 / 2, y: feet.1 - pic.0.1 as i32 };
            put(self.hwnd, at, pic.0, &pic.1)
        } else {
            // Nothing to see and nothing to click.
            put(self.hwnd, POINT { x: feet.0, y: feet.1 - 1 }, (1, 1), &[0; 4])
        };
        match done {
            Ok(()) => self.drawn = Some(key),
            Err(e) => log::debug(&format!("rafiqi walk: {e}")),
        }
    }
}

/// Every screen without the bars along its edges.
fn work_areas() -> Vec<RectI> {
    monitors::enumerate().into_iter().map(|m| monitors::work_area(m.rect).unwrap_or(m.rect)).collect()
}

fn tick() {
    let next = DESK.with_borrow_mut(|d| d.as_mut().filter(|d| d.visible).map(|d| (d.hwnd, d.tick())));
    if let Some((hwnd, ms)) = next {
        // The same timer again, with the wait that fits what he does now.
        unsafe { SetTimer(Some(hwnd), 1, ms, None) };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
enum Item {
    Line,
    Focus,
    StopFocus,
    Stay,
    WalkOn,
    GoHome,
    ComeOut,
    Wave,
    Cheer,
    /// The adhan once more, in five minutes.
    Again,
    Quiet30,
    Quiet60,
    Quiet180,
    Speak,
    Settings,
    Leave,
}

/// The lines of his menu, top to bottom.
fn items(focusing: bool, still: bool, home: Option<bool>, quiet: bool, adhan: bool) -> Vec<(Item, &'static str)> {
    let mut v = vec![if focusing { (Item::StopFocus, tr("End the focus session")) } else { (Item::Focus, tr("Start a focus session")) }];
    if adhan {
        v.push((Item::Again, tr("Remind me of the prayer in 5 minutes")));
    }
    v.push(if still { (Item::WalkOn, tr("Walk around")) } else { (Item::Stay, tr("Stay here")) });
    match home {
        Some(true) => v.push((Item::ComeOut, tr("Come out"))),
        Some(false) => v.push((Item::GoHome, tr("Go home"))),
        None => {}
    }
    v.extend([(Item::Wave, tr("Wave")), (Item::Cheer, tr("Cheer")), (Item::Line, "")]);
    if quiet {
        v.push((Item::Speak, tr("Reminders on again")));
    } else {
        v.extend([(Item::Quiet30, tr("No reminders for 30 minutes")), (Item::Quiet60, tr("No reminders for an hour")), (Item::Quiet180, tr("No reminders for 3 hours"))]);
    }
    v.extend([(Item::Line, ""), (Item::Settings, tr("Settings")), (Item::Leave, tr("Leave the desktop"))]);
    v
}

fn menu(hwnd: HWND) {
    let Some(lines) = DESK.with_borrow(|d| {
        let d = d.as_ref()?;
        let home = d.house.as_ref().map(|_| d.walker.doing == Doing::Home);
        Some(items(d.walker.session.is_some(), d.walker.still, home, super::is_quiet(), super::just_prayed_for()))
    }) else {
        return;
    };
    // The menu pumps messages, so nothing is borrowed while it is open.
    let picked = unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        for (item, label) in &lines {
            let kind = if *item == Item::Line { MF_SEPARATOR } else { MF_STRING };
            let _ = AppendMenuW(menu, kind, *item as usize, &HSTRING::from(*label));
        }
        let at = cursor();
        // Else it stays open when the user clicks elsewhere.
        let _ = SetForegroundWindow(hwnd);
        let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, at.x, at.y, None, hwnd, None);
        let _ = DestroyMenu(menu);
        picked.0 as u32
    };
    let Some((item, _)) = lines.into_iter().find(|(i, _)| *i as u32 == picked && *i != Item::Line) else { return };
    DESK.with_borrow_mut(|d| {
        let Some(d) = d else { return };
        let t = now();
        match item {
            Item::Focus => d.walker.focus(t),
            Item::StopFocus => d.walker.stop_focus(t),
            Item::Stay | Item::WalkOn => {
                d.walker.still = item == Item::Stay;
                keep("still", if d.walker.still { "true" } else { "false" });
            }
            Item::Wave => d.walker.show_off(Doing::Wave, t),
            Item::Cheer => d.walker.show_off(Doing::Cheer, t),
            Item::Again => d.tx.send(AppEvent::AdhanAgain),
            Item::Quiet30 => super::be_quiet(30),
            Item::Quiet60 => super::be_quiet(60),
            Item::Quiet180 => super::be_quiet(180),
            Item::Speak => super::be_quiet(0),
            Item::GoHome => d.walker.go_home(t),
            Item::ComeOut => d.walker.come_out(t),
            Item::Settings => d.tx.send(AppEvent::Run(TrayCommand::OpenSettings)),
            Item::Leave => keep("walks", "false"),
            Item::Line => {}
        }
    });
    tick();
}

/// Into the config; its watcher tells the app, which calls `sync`.
fn keep(key: &str, value: &str) {
    if let Err(e) = crate::settings::edit::save_key("rafiqi", key, value) {
        log::debug(&format!("keeping rafiqi's {key} failed: {e}"));
    }
}

/// The wheel over him makes him larger or smaller.
fn wheel(hwnd: HWND, delta: i16) {
    let his = DESK.with_borrow_mut(|d| {
        let Some(d) = d.as_mut().filter(|d| d.hwnd == hwnd) else { return false };
        d.wheel += f32::from(delta) / 120.0 * NOTCH;
        true
    });
    if his {
        unsafe { SetTimer(Some(hwnd), TIMER_WHEEL, WHEEL_MS, None) };
    }
}

fn wheel_rests(hwnd: HWND) {
    let _ = unsafe { KillTimer(Some(hwnd), TIMER_WHEEL) };
    DESK.with_borrow_mut(|d| {
        let Some(d) = d else { return };
        let size = (d.cfg.size + std::mem::take(&mut d.wheel)).round().clamp(50.0, 200.0);
        if size != d.cfg.size {
            keep("size", &format!("{size}"));
        }
    });
}

/// The button goes down on him or on his house.
fn press(hwnd: HWND) {
    DESK.with_borrow_mut(|d| {
        let Some(d) = d else { return };
        if hwnd == d.hwnd {
            d.press = Some(Press { cursor: cursor(), at: (d.walker.x, d.walker.y), dragged: false });
        } else if let Some(h) = &mut d.house {
            h.press = Some(Press { cursor: cursor(), at: (h.at.0 as f32, h.at.1 as f32), dragged: false });
        }
    });
}

fn moved(hwnd: HWND) {
    let drags = DESK.with_borrow_mut(|d| {
        let Some(d) = d else { return false };
        let held = if hwnd == d.hwnd { &mut d.press } else { let Some(h) = &mut d.house else { return false }; &mut h.press };
        let Some(p) = held else { return false };
        let to = cursor();
        let (dx, dy) = (to.x - p.cursor.x, to.y - p.cursor.y);
        p.dragged |= dx.abs() > DRAG_PX || dy.abs() > DRAG_PX;
        if !p.dragged {
            return false;
        }
        let at = p.at;
        if hwnd == d.hwnd {
            if d.walker.doing != Doing::Held {
                d.walker.hold(now());
            }
            d.walker.x = at.0 + dx as f32;
            d.walker.y = at.1 - dy as f32;
        } else if let Some(h) = &mut d.house {
            h.at = (at.0 as i32 + dx, at.1 as i32 + dy);
        }
        true
    });
    if drags {
        tick();
    }
}

/// The button is up, or the press was taken away (`click` is false then).
fn released(hwnd: HWND, click: bool) {
    DESK.with_borrow_mut(|d| {
        let Some(d) = d else { return };
        let t = now();
        if hwnd == d.hwnd {
            let Some(p) = d.press.take() else { return };
            if p.dragged {
                // He falls onto the ground of the screen he was let go over.
                let at = POINT { x: d.walker.x as i32, y: d.area.bottom - 1 - d.walker.y as i32 };
                if let Some((area, _)) = screen_at(at) {
                    d.walker.y = (area.bottom - 1 - at.y).max(0) as f32;
                    d.area = area;
                }
                d.walker.let_go(t);
            } else if click {
                // Poked, he comes under the island and says hello.
                d.tx.send(AppEvent::Summon(crate::prayer::Kind::Hello));
            }
        } else if let Some(h) = &mut d.house {
            let Some(p) = h.press.take() else { return };
            if p.dragged {
                let middle = POINT { x: h.at.0 + h.picture.0.0 as i32 / 2, y: h.at.1 + h.picture.0.1 as i32 / 2 };
                if let Some((area, _)) = screen_at(middle) {
                    h.at = inside(h.at, h.picture.0, area);
                }
                h.placed = true;
                if let Err(e) = kept::save(&data_dir().join(HOUSE_PLACE), &Some(h.at)) {
                    log::debug(&format!("keeping his house's place failed: {e}"));
                }
            } else if click {
                if d.walker.doing == Doing::Home { d.walker.come_out(t) } else { d.walker.go_home(t) }
            }
        }
    });
    tick();
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wparam.0 == TIMER_WHEEL => wheel_rests(hwnd),
        WM_TIMER => tick(),
        WM_MOUSEWHEEL => wheel(hwnd, (wparam.0 >> 16) as i16),
        WM_LBUTTONDOWN => {
            press(hwnd);
            // Outside the borrow: capturing sends messages.
            unsafe { SetCapture(hwnd) };
        }
        WM_MOUSEMOVE => moved(hwnd),
        WM_LBUTTONUP => {
            released(hwnd, true);
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        WM_CAPTURECHANGED => released(hwnd, false),
        WM_RBUTTONUP => menu(hwnd),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_lies_over_another_and_is_cut_at_the_edge() {
        let mut under = ((2, 1), vec![10, 10, 10, 255, 20, 20, 20, 255]);
        over(&mut under, &((2, 1), vec![0, 0, 0, 0, 9, 9, 9, 255]), (0, 0));
        assert_eq!(under.1, [10, 10, 10, 255, 9, 9, 9, 255]);
        over(&mut under, &((1, 1), vec![1, 1, 1, 255]), (5, 0));
        assert_eq!(under.1, [10, 10, 10, 255, 9, 9, 9, 255], "outside it");
    }

    #[test]
    fn walking_left_he_looks_left() {
        let pic = ((2, 2), vec![1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4]);
        assert_eq!(mirrored(&pic).1, [2, 2, 2, 2, 1, 1, 1, 1, 4, 4, 4, 4, 3, 3, 3, 3]);
    }

    #[test]
    fn he_finds_the_way_over_the_screens() {
        let s = |l, r| RectI { left: l, top: 0, right: r, bottom: 1000 };
        let all = [s(0, 1900), s(1900, 3800), s(-1900, 0)];
        assert_eq!(beside(&all, all[0], false), Some(all[1]));
        assert_eq!(beside(&all, all[0], true), Some(all[2]));
        assert_eq!(beside(&all, all[1], false), None);
        assert!(leads(&all, all[2], all[1]) && leads(&all, all[1], all[2]));
        let above = RectI { left: 0, top: -1000, right: 1900, bottom: 0 };
        assert!(!leads(&[all[0], above], all[0], above), "he can't climb");
    }

    #[test]
    fn the_session_counts_down() {
        assert_eq!(clock(25 * 60_000), "25:00");
        assert_eq!(clock(59_001), "1:00");
        assert_eq!(clock(1), "0:01");
        assert_eq!(clock(0), "0:00");
    }

    #[test]
    fn the_house_stays_on_its_screen() {
        let area = RectI { left: 0, top: 0, right: 1000, bottom: 700 };
        assert_eq!(inside((900, 650), (300, 200), area), (700, 500));
        assert_eq!(inside((-50, 20), (300, 200), area), (0, 20));
    }

    #[test]
    fn his_menu_offers_what_he_can_do_now() {
        let has = |v: &[(Item, &str)], i| v.iter().any(|x| x.0 == i);
        let out = items(false, false, Some(false), false, false);
        assert!(has(&out, Item::Focus) && has(&out, Item::Stay) && has(&out, Item::GoHome));
        let home = items(true, true, Some(true), true, true);
        assert!(has(&home, Item::StopFocus) && has(&home, Item::WalkOn) && has(&home, Item::ComeOut));
        assert!(has(&out, Item::Quiet30) && !has(&out, Item::Speak) && !has(&out, Item::Again));
        assert!(has(&home, Item::Speak) && has(&home, Item::Again) && !has(&home, Item::Quiet30));
        let none = items(false, false, None, false, false);
        assert!(!has(&none, Item::GoHome) && !has(&none, Item::ComeOut));
    }

    #[test]
    fn he_is_drawn_at_one_scale_whatever_he_does() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let stand = built_in(&art::IDLE, 110).expect("reads");
        assert!((108..=112).contains(&stand[0].0.1), "{:?}", stand[0].0);
        for frames in [&art::WALK[..], &art::READ[..], &art::DESK[..]] {
            let v = built_in(frames, 110).expect("reads");
            assert!(v.iter().all(|p| p.0 == v[0].0), "every frame has the same size");
            assert!(v[0].0.1 <= 125, "{:?}", v[0].0);
        }
    }
}
