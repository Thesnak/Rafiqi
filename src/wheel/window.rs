//! The ring's window and drop target. The window is blank until a drag with
//! files reaches it; only then is the ring drawn.

use std::sync::{Arc, Mutex, MutexGuard, Once, Weak};

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINTL, WPARAM};
use windows::Win32::Graphics::DirectWrite::IDWriteFactory;
use windows::Win32::Graphics::Gdi::{CreateEllipticRgn, DeleteObject, SetWindowRgn};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{DROPEFFECT, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, RegisterDragDrop, RevokeDragDrop};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, RegisterClassExW, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SetWindowPos, ShowWindow, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{BOOL, IUnknownImpl, PCWSTR, Ref, Result, implement, w};

use super::layout::{Aim, SIZE, on_ring, placed};
use super::{button_down, look, set_shown};
use crate::clipboard::dragout;
use crate::config::Theme;
use crate::events::{AppEvent, EventSender};
use crate::layout::RectI;
use crate::log;
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::shelf::drop::taken;
use crate::taskbar::drop::dropped_files;
use crate::tools::convert::{self, Kind, To};
use crate::tools::{self, documents};
use crate::ui::painter::{Painter, TextCache, draw_on};

const CLASS: PCWSTR = w!("RafiqiWheel");

/// One thing the ring can do: which files, taken as what, become what.
#[derive(Clone)]
pub struct Choice {
    pub files: Vec<String>,
    pub kind: Kind,
    pub to: To,
}

/// The ring's faces for these files: formats, then tools, an empty one left
/// out. None at all opens no ring.
pub fn faces(files: &[String]) -> Vec<Vec<Choice>> {
    let formats = convert::together(files).map_or_else(Vec::new, |(kind, files)| {
        let to = convert::offers(kind, &files, documents::engine(kind));
        to.into_iter().map(|to| Choice { files: files.clone(), kind, to }).collect()
    });
    let tools = convert::tools(files).into_iter().map(|(to, kind, files)| Choice { files, kind, to }).collect();
    [formats, tools].into_iter().filter(|face: &Vec<Choice>| !face.is_empty()).collect()
}

/// Cuts the window's corners off, so that what shows there gets the drag. A
/// little outside the circle: a region has hard edges, the glass smooth ones.
fn cut_corners(hwnd: HWND, w: i32, h: i32) {
    // SAFETY: the window owns the region once it has taken it.
    unsafe {
        let region = CreateEllipticRgn(-2, -2, w + 3, h + 3);
        if !region.is_invalid() && SetWindowRgn(hwnd, Some(region), true) == 0 {
            log::debug("wheel: corners not cut");
            let _ = DeleteObject(region.into());
        }
    }
}

/// What the ring shows once a drag has earned it, and where the pointer is on it.
struct Ring {
    faces: Vec<Vec<Choice>>,
    /// The face that is up.
    face: usize,
    aim: Aim,
    /// Where the pointer was last, from the centre; `None` when it has left.
    at: Option<(f32, f32)>,
    /// The choice under it.
    on: Option<usize>,
}

impl Ring {
    /// `from`: where the pointer is as the ring opens, from the centre.
    fn new(faces: Vec<Vec<Choice>>, from: (f32, f32)) -> Ring {
        let aim = Aim::new(faces.first().map_or(0, Vec::len), from);
        Ring { faces, face: 0, aim, at: None, on: None }
    }

    fn choices(&self) -> &[Choice] {
        self.faces.get(self.face).map_or(&[], Vec::as_slice)
    }

    /// Follows the pointer; whether another choice is under it now.
    fn over(&mut self, at: Option<(f32, f32)>) -> bool {
        self.at = at;
        let on = at.and_then(|at| self.aim.slot(at));
        std::mem::replace(&mut self.on, on) != on
    }

    fn chosen(&self) -> Option<&Choice> {
        self.choices().get(self.on?)
    }

    /// Whether there is another face to turn to.
    fn turns(&self) -> bool {
        self.faces.len() > 1
    }

    /// Puts this face up. The pointer has not moved, so what is under it is
    /// worked out from where it was.
    fn show(&mut self, face: usize) {
        self.face = face;
        self.aim.recount(self.choices().len());
        self.over(self.at);
    }

    /// Turns the next face up, if `draw` can draw it: a drop must do what the
    /// user sees.
    fn turn(&mut self, draw: impl FnOnce(&Ring) -> bool) {
        let was = self.face;
        self.show((was + 1) % self.faces.len().max(1));
        if !draw(self) {
            self.show(was);
        }
    }
}

/// A screen point as an offset in DIPs from the middle of the ring's window.
fn from_centre(rect: RectI, scale: f32, (x, y): (i32, i32)) -> (f32, f32) {
    let dx = (x - rect.left) as f32 - rect.width() as f32 / 2.0;
    let dy = (y - rect.top) as f32 - rect.height() as f32 / 2.0;
    (dx / scale, dy / scale)
}

/// What changes while a drag is over the window. The `Wheel` turns the ring, so
/// it can reach this too.
struct State {
    visual: IslandVisual,
    cache: TextCache,
    dwrite: IDWriteFactory,
    theme: Theme,
    scale: f32,
    /// `None` until a drag has earned the ring.
    ring: Option<Ring>,
    /// The `Wheel` was dropped: no ring may open any more.
    gone: bool,
}

impl State {
    /// Draws the ring as it is; whether that worked.
    fn draw(&self, ring: &Ring) -> bool {
        let choices: Vec<To> = ring.choices().iter().map(|c| c.to).collect();
        let look = |p: &mut Painter| look::draw(p, &choices, ring.on, ring.face, ring.faces.len());
        let drawn = draw_on(self.visual.content_surface(), &self.dwrite, &self.cache, &self.theme, self.scale, look);
        drawn.inspect_err(|e| log::debug(&format!("wheel: not drawn: {e}"))).is_ok()
    }

    fn paint(&self) {
        if let Some(ring) = &self.ring {
            self.draw(ring);
        }
    }

    fn turn(&mut self) {
        if let Some(mut ring) = self.ring.take() {
            if ring.turns() {
                ring.turn(|r| self.draw(r));
            }
            self.ring = Some(ring);
        }
    }
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

/// Takes the drag over the ring's window. OLE calls it on the UI thread; the
/// lock is only what `implement` asks for. It is never held while asking the
/// source for data, which pumps messages: the timer locks it too.
#[implement(IDropTarget)]
struct Target {
    hwnd: isize,
    tx: EventSender,
    rect: RectI,
    scale: f32,
    state: Arc<Mutex<State>>,
}

impl Target {
    fn hide(&self) {
        set_shown(false);
        // SAFETY: a window that is gone fails this.
        unsafe {
            let _ = ShowWindow(HWND(self.hwnd as *mut _), SW_HIDE);
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    fn from_centre(&self, pt: &POINTL) -> (f32, f32) {
        from_centre(self.rect, self.scale, (pt.x, pt.y))
    }

    /// Shapes the blank window into the ring and lets it spring out.
    fn open_ring(&self, state: &mut State, ring: Ring) -> Result<()> {
        let (w, h) = (self.rect.width() as f32, self.rect.height() as f32);
        state.visual.set_theme(&state.theme)?;
        state.visual.set_shape(Vector2 { x: w, y: h }, Vector2 { x: 0.0, y: 0.0 }, w / 2.0, None, 0.0, false)?;
        state.ring = Some(ring);
        state.paint();
        // Not while blank: in a screen's corner the pointer is outside the circle.
        cut_corners(HWND(self.hwnd as *mut _), self.rect.width(), self.rect.height());
        state.visual.pop(Vector2 { x: w / 2.0, y: h / 2.0 }, true)?;
        set_shown(true);
        Ok(())
    }

    /// Follows the pointer; drawn again only when the choice changes.
    fn over(&self, pt: &POINTL, effect: *mut DROPEFFECT) {
        let mut state = self.state();
        let Some(ring) = &mut state.ring else {
            answer(effect, false);
            return;
        };
        let changed = ring.over(Some(self.from_centre(pt)));
        answer(effect, ring.on.is_some());
        if changed {
            state.paint();
        }
    }
}

/// Copy or link on a choice, nothing elsewhere: never a move.
fn answer(effect: *mut DROPEFFECT, chosen: bool) -> DROPEFFECT {
    // SAFETY: OLE passes a valid effect for the call (checked anyway).
    let Some(e) = (unsafe { effect.as_mut() }) else { return DROPEFFECT_NONE };
    *e = if chosen { taken(*e) } else { DROPEFFECT_NONE };
    *e
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        // Coming back to a ring already open must not make it spring again.
        let blank = self.state().ring.is_none();
        if blank {
            // Asking for the files pumps messages, and the timer may drop the
            // `Wheel` meanwhile: keep the target alive until we are done.
            let _alive: IDropTarget = self.to_interface();
            let files = if dragout::running() { Vec::new() } else { data.as_ref().map(dropped_files).unwrap_or_default() };
            // Not under the lock: this looks at the disk and for Office.
            let faces = faces(&files);
            let mut state = self.state();
            if state.gone {
                // Hiding would say there is no ring, and by now there may be another's.
                answer(effect, false);
                return Ok(());
            }
            if faces.is_empty() {
                drop(state);
                // Out of the way, so what lies beneath gets the drag.
                self.hide();
            } else {
                let ring = Ring::new(faces, self.from_centre(pt));
                if let Err(e) = self.open_ring(&mut state, ring) {
                    log::debug(&format!("wheel: no ring: {e}"));
                    // A window with no ring to see must not swallow the drop.
                    state.ring = None;
                    drop(state);
                    self.hide();
                }
            }
        }
        self.over(pt, effect);
        Ok(())
    }

    fn DragOver(&self, _keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.over(pt, effect);
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        let mut state = self.state();
        if state.ring.as_mut().is_some_and(|r| r.over(None)) {
            state.paint();
        }
        drop(state);
        // Let go where nothing is taken, OLE leaves instead of dropping: out of
        // the way at once, not when the timer next looks.
        if !button_down() {
            self.hide();
        }
        Ok(())
    }

    fn Drop(&self, _data: Ref<IDataObject>, _keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let mut state = self.state();
        let chosen = state.ring.as_mut().and_then(|r| {
            r.over(Some(self.from_centre(pt)));
            r.chosen().cloned()
        });
        drop(state);
        // Gone at once, though the window itself waits for the timer.
        self.hide();
        if answer(effect, chosen.is_some()) == DROPEFFECT_NONE {
            return Ok(());
        }
        if let Some(Choice { files, kind, to }) = chosen {
            self.tx.send(AppEvent::Tool(tools::News::Convert { files, kind, to }));
        }
        Ok(())
    }
}

fn register_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return };
        // A class of its own: a ready-made one such as STATIC gets no drag.
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// The ring's window; dropping it takes the drop target and the window away.
pub struct Wheel {
    hwnd: HWND,
    rect: RectI,
    scale: f32,
    /// The drop target's, which goes before the window does.
    state: Weak<Mutex<State>>,
}

impl Wheel {
    /// A blank window around `pointer` (screen px), whole on `mon`. Must be
    /// called on the UI thread, which has OLE.
    pub fn open(dev: &RenderDevice, theme: &Theme, pointer: (i32, i32), mon: &MonitorInfo, tx: EventSender) -> Result<Wheel> {
        register_class();
        let rect = placed(pointer, (SIZE * mon.scale).round() as i32, mon.rect);
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
        let (w, h) = (rect.width(), rect.height());
        let hwnd = unsafe {
            CreateWindowExW(ex, CLASS, w!("Rafiqi wheel"), WS_POPUP, rect.left, rect.top, w, h, None, None, Some(GetModuleHandleW(None)?.into()), None)?
        };
        // From here on, an error drops this and so destroys the window.
        let mut wheel = Wheel { hwnd, rect, scale: mon.scale, state: Weak::new() };
        let on = BOOL(1);
        unsafe {
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&on as *const BOOL).cast(), size_of::<BOOL>() as u32);
        }
        let mut visual = IslandVisual::new(dev, hwnd)?;
        visual.resize_content(dev, w as f32, h as f32)?;
        let (dwrite, theme) = (dev.dwrite.clone(), theme.clone());
        let state = Arc::new(Mutex::new(State { visual, cache: TextCache::default(), dwrite, theme, scale: mon.scale, ring: None, gone: false }));
        wheel.state = Arc::downgrade(&state);
        let target: IDropTarget = Target { hwnd: hwnd.0 as isize, tx, rect, scale: mon.scale, state }.into();
        unsafe {
            RegisterDragDrop(hwnd, &target)?;
            SetWindowPos(hwnd, Some(HWND_TOPMOST), rect.left, rect.top, w, h, SWP_SHOWWINDOW | SWP_NOACTIVATE)?;
        }
        Ok(wheel)
    }

    /// Whether letting go at `pointer` (screen px) is for the ring to answer:
    /// a choice is made, and the middle cancels.
    pub fn holds(&self, pointer: (i32, i32)) -> bool {
        let shown = self.state.upgrade().is_some_and(|s| lock(&s).ring.is_some());
        shown && on_ring(from_centre(self.rect, self.scale, pointer))
    }

    /// Turns the ring to its other face, if it has one.
    pub fn turn(&self) {
        let Some(state) = self.state.upgrade() else { return };
        lock(&state).turn();
    }
}

impl Drop for Wheel {
    fn drop(&mut self) {
        // The target may still be asking its source for the files.
        if let Some(state) = self.state.upgrade() {
            lock(&state).gone = true;
        }
        set_shown(false);
        unsafe {
            let _ = RevokeDragDrop(self.hwnd);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn made(face: &[Choice]) -> Vec<To> {
        face.iter().map(|c| c.to).collect()
    }

    #[test]
    fn each_face_has_what_fits() {
        let picture = faces(&s(&["D:\\a.png"]));
        assert_eq!(picture.len(), 2);
        assert!(made(&picture[0]).contains(&To::Jpg) && !made(&picture[0]).contains(&To::Png));
        assert_eq!(made(&picture[1]), [To::Half, To::Smaller, To::Gray, To::Clean, To::Edit, To::Zip]);
        assert_eq!(made(&faces(&s(&["D:\\a.pdf"]))[1]), [To::Pages, To::Split, To::Zip]);
        assert_eq!(made(&faces(&s(&["D:\\a.pdf", "D:\\b.pdf"]))[1]), [To::Merge, To::Split, To::Zip]);
        // Nothing to convert: the ring opens on its tools.
        let program = faces(&s(&["D:\\a.exe"]));
        assert_eq!(program.iter().map(|f| made(f)).collect::<Vec<_>>(), [[To::Zip]]);
        assert!(faces(&s(&["D:\\a.zip"])).is_empty());
        assert!(faces(&[]).is_empty());
    }

    #[test]
    fn in_a_mixed_lot_each_choice_takes_the_files_it_can_use() {
        let all = s(&["D:\\a.exe", "D:\\b.png"]);
        let choices: Vec<Choice> = faces(&all).into_iter().flatten().collect();
        assert_eq!(choices.len(), 4 + 6);
        for c in choices {
            if c.to == To::Zip {
                assert_eq!((c.files, c.kind), (all.clone(), Kind::Any));
            } else {
                assert_eq!((c.files, c.kind), (s(&["D:\\b.png"]), Kind::Picture), "{:?}", c.to);
            }
        }
    }

    /// A ring of four formats and six tools, opened with the pointer at `from`.
    fn ring(from: (f32, f32)) -> Ring {
        let ring = Ring::new(faces(&s(&["D:\\a.png"])), from);
        assert_eq!(ring.faces.iter().map(Vec::len).collect::<Vec<_>>(), [4, 6]);
        ring
    }

    #[test]
    fn turning_keeps_the_aim() {
        let mut r = ring((0.0, 0.0));
        let left = Some((-88.0, -20.0));
        assert!(r.over(left));
        assert_eq!(r.on, Some(3));
        // The pointer rests, a little up, and the slot there is the last of six.
        r.turn(|_| true);
        assert_eq!((r.on, r.chosen().map(|c| c.to)), (Some(5), Some(To::Zip)));
        r.turn(|_| true);
        assert_eq!((r.on, r.chosen().map(|c| c.to)), (Some(3), Some(To::Bmp)));
    }

    #[test]
    fn a_face_that_cannot_be_drawn_is_not_turned_to() {
        let mut r = ring((0.0, 0.0));
        r.over(Some((-88.0, -20.0)));
        let mut asked = None;
        r.turn(|r| {
            asked = r.chosen().map(|c| c.to);
            false
        });
        assert_eq!(asked, Some(To::Zip));
        assert_eq!((r.face, r.on, r.chosen().map(|c| c.to)), (0, Some(3), Some(To::Bmp)));
    }

    #[test]
    fn turning_earns_no_choice() {
        // Opened with the pointer on a slot already, which hasn't moved since.
        let mut r = ring((88.0, 0.0));
        r.over(Some((88.0, 0.0)));
        r.turn(|_| true);
        assert_eq!(r.on, None);
        // Nor does it while the pointer is off the ring.
        let mut r = ring((0.0, 0.0));
        r.over(Some((88.0, 0.0)));
        r.over(None);
        r.turn(|_| true);
        assert_eq!(r.on, None);
    }

    #[test]
    fn only_the_corners_are_cut_off() {
        use windows::Win32::Graphics::Gdi::{CreateRectRgn, GetWindowRgn, PtInRegion};
        register_class();
        unsafe {
            // Never shown.
            let instance = GetModuleHandleW(None).unwrap();
            let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, w!(""), WS_POPUP, 0, 0, 260, 260, None, None, Some(instance.into()), None).unwrap();
            cut_corners(hwnd, 260, 260);
            let region = CreateRectRgn(0, 0, 0, 0);
            GetWindowRgn(hwnd, region);
            let has = |x, y| PtInRegion(region, x, y).as_bool();
            assert!(has(130, 130) && has(130, 0) && has(0, 130) && has(259, 130) && has(130, 259));
            assert!(!has(5, 5) && !has(254, 5) && !has(5, 254) && !has(254, 254));
            let _ = DeleteObject(region.into());
            let _ = DestroyWindow(hwnd);
        }
    }

    /// Rings of 1, 2, 4, 5 and 7 choices, dark and light, in English and Arabic,
    /// and the tools in every other language. Without a background.
    #[test]
    #[ignore = "draws a picture"]
    fn picture_wheel() {
        use crate::config::{Config, Rgba};
        use crate::i18n::{Lang, set};
        use crate::ui::painter::shot;
        let themes = Config::default().themes;
        let ring = |name: &str, theme: &str, choices: &[To], on: Option<usize>, face: usize, faces: usize| {
            shot::clear(&format!("ring-{theme}-{}-{name}", crate::i18n::current().code()), SIZE as u32, SIZE as u32, |p| {
                p.theme = Box::leak(Box::new(themes[theme].clone()));
                // Stands in for the glass, which only the compositor draws.
                let glass = p.theme.tint;
                p.circle(SIZE / 2.0, SIZE / 2.0, SIZE / 2.0, Rgba(glass.0, glass.1, glass.2, 0xE0));
                look::draw(p, choices, on, face, faces);
            });
        };
        let of = |file: &str, face: usize| made(&faces(&s(&[file]))[face]);
        let seven = [To::Pdf, To::Docx, To::Txt, To::Rtf, To::Jpg, To::Pptx, To::Mp4Small];
        for lang in Lang::ALL {
            set(lang);
            if ![Lang::En, Lang::Ar].contains(&lang) {
                ring("6-tools", "glass", &of("a.png", 1), Some(1), 1, 2);
                ring("3-pdf", "glass", &of("a.pdf", 1), Some(1), 1, 2);
                continue;
            }
            for theme in ["glass", "light"] {
                ring("1", theme, &of("a.exe", 0), None, 0, 1);
                ring("1-on", theme, &of("a.exe", 0), Some(0), 0, 1);
                ring("2", theme, &of("a.mp4", 1), Some(1), 1, 2);
                ring("4", theme, &of("a.png", 0), Some(1), 0, 2);
                ring("6-tools", theme, &of("a.png", 1), Some(4), 1, 2);
                ring("3-pdf", theme, &of("a.pdf", 1), Some(0), 1, 2);
                ring("7", theme, &seven, Some(6), 0, 2);
            }
        }
        set(Lang::En);
    }
}
