//! What the island asks before it makes something: which pages of a PDF, or
//! what part of a picture and how small.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use super::convert::{How, Kind, To, called, cannot, ending_of};
use super::crop::{self, Drag, Edit};
use super::panel::{BUTTON_ALPHA, BUTTON_H, GLYPH_CLOSE, HEAD, PAD, ToolAction, button, corner, faint, fit, fitted, head};
use super::{News, pages, pdfdoc};
use crate::clipboard::watch::read_text;
use crate::config::Rgba;
use crate::events::{AppEvent, EventSender};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::net;
use crate::render::device::RenderDevice;
use crate::render::image::upload_pbgra;
use crate::render::picture;
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

/// The preview's longest side, in pixels.
const PREVIEW: u32 = 900;
/// What Windows types for Ctrl+V.
const CTRL_V: char = '\u{16}';
const GAP: f32 = 16.0;
const ROW: f32 = 24.0;
const LINE: f32 = 18.0;
const FIELD_H: f32 = 34.0;
/// The sliders: the least they go to, their steps, and the room for "100%".
const FROM: u8 = 10;
const STEP: f32 = 5.0;
const VALUE_W: f32 = 42.0;
/// How dark it is outside the frame, and the length and width of its corners.
const SHADE: Rgba = Rgba(0, 0, 0, 0x99);
const CORNER: f32 = 12.0;
const CORNER_W: f32 = 3.0;

/// What was found out about the file.
#[derive(Debug)]
pub enum Seen {
    Picture { size: (u32, u32), shown: (u32, u32), px: Vec<u8> },
    Pages(usize),
}

enum Known {
    /// Not yet, or several pictures, which show no preview.
    Nothing,
    Picture { bmp: ID2D1Bitmap1, size: (u32, u32), shown: (u32, u32) },
    Pages(usize),
    /// It can't be opened, and why.
    Trouble(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Held {
    Frame(Drag),
    Size,
    Quality,
}

pub struct Form {
    pub kind: Kind,
    pub to: To,
    pub files: Vec<String>,
    known: Known,
    pub field: Field,
    edit: Edit,
    held: Option<Held>,
    /// Where the preview and the sliders were drawn last.
    preview: RectF,
    size: RectF,
    quality: RectF,
}

fn see(file: &str, to: To) -> Result<Seen, String> {
    let path = std::path::Path::new(file);
    if to == To::Pages {
        return pages::count(path).map(Seen::Pages);
    }
    let read = || -> windows::core::Result<Seen> {
        let wic = picture::factory()?;
        let p = picture::open(&wic, path)?;
        let (w, h, px) = picture::pixels(&wic, &p, PREVIEW)?;
        Ok(Seen::Picture { size: picture::size(&p)?, shown: (w, h), px })
    };
    read().map_err(|e| cannot(k!("Windows can't read that picture"), e))
}

fn save_width(p: &Painter) -> f32 {
    fit(p, tr("Save a copy"), 110.0)
}

/// A slider's value with the pointer at `x`.
fn value_at(bar: RectF, x: f32) -> u8 {
    let part = ((x - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0);
    let v = f32::from(FROM) + part * f32::from(100 - FROM);
    ((v / STEP).round() * STEP) as u8
}

fn part_of(v: u8) -> f32 {
    f32::from(v.saturating_sub(FROM)) / f32::from(100 - FROM)
}

/// Whether any of these may come out as a JPG, which alone has a quality.
fn takes_quality(files: &[String]) -> bool {
    files.iter().any(|f| !["png", "bmp", "tif", "tiff"].contains(&ending_of(f).as_str()))
}

impl Form {
    pub fn new(files: Vec<String>, kind: Kind, to: To) -> Form {
        let none = RectF { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
        Form { kind, to, files, known: Known::Nothing, field: Field::default(), edit: Edit::default(), held: None, preview: none, size: none, quality: none }
    }

    /// Looks at the file in the background; answers with `News::Looked`.
    pub fn look(&self, tx: EventSender) {
        if let [file] = self.files.as_slice() {
            let (file, to) = (file.clone(), self.to);
            net::spawn("look", move || {
                let seen = see(&file, to);
                tx.send(AppEvent::Tool(News::Looked { file, to, seen }));
            });
        }
    }

    /// Takes the answer, if it is about this file.
    pub fn looked(&mut self, dev: &RenderDevice, file: &str, to: To, seen: &Result<Seen, String>) -> bool {
        if self.to != to || self.files != [file] {
            return false;
        }
        self.known = match seen {
            Ok(Seen::Pages(n)) => Known::Pages(*n),
            Ok(Seen::Picture { size, shown, px }) => match upload_pbgra(dev, shown.0, shown.1, px) {
                Ok(bmp) => Known::Picture { bmp, size: *size, shown: *shown },
                // Without a preview the size can still be chosen.
                Err(_) => Known::Nothing,
            },
            Err(why) => Known::Trouble(why.clone()),
        };
        true
    }

    /// The pages the field names, once it is known how many there are.
    fn chosen(&self) -> Option<Vec<usize>> {
        let Known::Pages(n) = self.known else { return None };
        pdfdoc::chosen(&self.field.text, n)
    }

    /// What was asked for; `None` while something is missing.
    pub fn answer(&self) -> Option<How> {
        match (&self.known, self.to) {
            (Known::Trouble(_), _) => None,
            (_, To::Pages) => self.chosen().map(|_| How::Pages(self.field.text.clone())),
            _ => Some(How::Edit(self.edit)),
        }
    }

    pub fn type_char(&mut self, c: char, hwnd: HWND) {
        match c {
            CTRL_V => {
                if let Some(t) = read_text(hwnd) {
                    self.field.paste(&t);
                }
            }
            c => self.field.type_char(c),
        }
    }

    pub fn press(&mut self, x: f32, y: f32) -> bool {
        let on = |r: RectF| RectF { x: r.x - 8.0, w: r.w + 16.0, ..r }.contains(x, y);
        self.held = if on(self.size) {
            Some(Held::Size)
        } else if on(self.quality) {
            Some(Held::Quality)
        } else if matches!(self.known, Known::Picture { .. }) {
            Drag::begin(self.edit.crop, self.preview, x, y).map(Held::Frame)
        } else {
            None
        };
        // A slider goes where it was pressed; a frame waits to be dragged, so
        // that a click changes nothing.
        if self.held.is_some_and(|h| !matches!(h, Held::Frame(_))) {
            self.drag(x, y);
        }
        self.held.is_some()
    }

    pub fn drag(&mut self, x: f32, y: f32) {
        match self.held {
            Some(Held::Frame(d)) => self.edit.crop = d.to(self.preview, x, y),
            Some(Held::Size) => self.edit.size = value_at(self.size, x),
            Some(Held::Quality) => self.edit.quality = value_at(self.quality, x),
            None => {}
        }
    }

    pub fn let_go(&mut self) {
        self.held = None;
    }

    pub fn draw(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        head(p, r, &called(self.kind, &self.files));
        corner(p, r, GLYPH_CLOSE, 11.0, ToolAction::Clear, hits);
        let all = r.inset(PAD);
        let inner = RectF { y: all.y + HEAD + 8.0, h: all.h - HEAD - 8.0, ..all };
        if self.to == To::Pages { self.draw_pages(p, inner, hits) } else { self.draw_edit(p, inner, hits) }
    }

    /// The button at the right end of `row`.
    fn save(&self, p: &mut Painter, row: RectF, hits: &mut Vec<HitRegion>) {
        if self.answer().is_some() {
            let w = save_width(p).min(row.w);
            button(p, RectF { x: row.x + row.w - w, w, h: BUTTON_H, ..row }, None, tr("Save a copy"), ToolAction::Save, hits);
        }
    }

    fn draw_pages(&self, p: &mut Painter, inner: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let st = TextStyle { size: 12.0, color: theme.subtext, ..TextStyle::default() };
        p.text(tr("Which pages go into the new file?"), RectF { h: LINE, ..inner }, &st);
        let field = RectF { y: inner.y + LINE + 6.0, h: FIELD_H, ..inner };
        p.round_rect(field, 10.0, faint(theme.text, BUTTON_ALPHA));
        self.field.draw(p, RectF { x: field.x + 12.0, w: field.w - 24.0, ..field }, "1-3, 5", 14.0);
        hits.push(HitRegion { rect: field, action: Action::Tool(ToolAction::Type), drag: false });
        let says = match (&self.known, self.chosen()) {
            (Known::Trouble(why), _) => why.clone(),
            (Known::Pages(n), Some(pages)) => trf("{} of {} pages", &[&pages.len(), n]),
            (Known::Pages(n), None) if self.field.text.trim().is_empty() => trf("It has {} pages. For example: 1-3, 5", &[n]),
            (Known::Pages(_), None) => tr("That file doesn't have those pages").into(),
            _ => String::new(),
        };
        // In a low island the button stands beside the line below the field.
        let under = field.y + FIELD_H + 6.0;
        let foot = (inner.y + inner.h - BUTTON_H).max(under);
        let w = if foot < under + LINE { inner.w - save_width(p) - 8.0 } else { inner.w };
        p.text(&says, RectF { y: under, h: LINE, w, ..inner }, &st);
        self.save(p, RectF { y: foot, ..inner }, hits);
    }

    fn draw_edit(&mut self, p: &mut Painter, inner: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let mut side = inner;
        if self.files.len() == 1 {
            let w = (inner.w - GAP) * 0.5;
            let place = RectF { w, ..inner };
            side = RectF { x: inner.x + w + GAP, w: inner.w - w - GAP, ..inner };
            if let Known::Picture { bmp, shown, .. } = &self.known {
                // Room for the frame's corners, which lie on its edge.
                self.preview = fitted(*shown, place.inset(CORNER_W));
                p.image(bmp, self.preview, 0.0);
                draw_frame(p, self.preview, crop::shown(self.edit.crop, self.preview), theme.text);
            }
        }
        let st = TextStyle { size: 12.0, color: theme.subtext, ..TextStyle::default() };
        // In a low island the button stands beside the first line, not at the foot.
        let rows = if takes_quality(&self.files) { 2.0 } else { 1.0 };
        let low = side.h < LINE + 8.0 + rows * ROW + 4.0 + BUTTON_H;
        let (line, top) = if low {
            (RectF { y: side.y + (BUTTON_H - LINE) / 2.0, h: LINE, w: (side.w - save_width(p) - 8.0).max(0.0), ..side }, side.y + BUTTON_H + 2.0)
        } else {
            (RectF { h: LINE, ..side }, side.y + LINE + 8.0)
        };
        match &self.known {
            Known::Trouble(why) => {
                let wraps = TextStyle { ellipsis: false, ..st };
                return p.text(why, RectF { h: 3.0 * LINE, ..side }, &wraps);
            }
            Known::Picture { size, .. } => {
                let (w, h) = self.edit.scaled(crop::cut(self.edit.crop, *size).1);
                p.text(&format!("{w} × {h}"), line, &TextStyle { size: 13.0, weight: 600, color: theme.text, ..st });
            }
            _ if self.files.len() > 1 => p.text(tr("The same for all of them"), line, &st),
            _ => {}
        }
        let words = [tr("Size"), tr("Quality")];
        let label_w = words.iter().map(|w| p.text_width(w, &st).ceil()).fold(0.0, f32::max).min(side.w * 0.4) + 14.0;
        let mut y = top;
        let mut row = |p: &mut Painter, label: &str, v: u8| {
            p.text(label, RectF { y, h: ROW, w: label_w, ..side }, &st);
            let bar = RectF { x: side.x + label_w, y: y + 4.0, w: side.w - label_w - VALUE_W - 8.0, h: ROW - 8.0 };
            p.slider(bar, part_of(v), theme.accent);
            let value = RectF { x: side.x + side.w - VALUE_W, y, w: VALUE_W, h: ROW };
            p.text(&format!("{v}%"), value, &TextStyle { align: Align::Right, ..st });
            y += ROW;
            RectF { y: y - ROW, h: ROW, ..bar }
        };
        self.size = row(p, words[0], self.edit.size);
        self.quality = if takes_quality(&self.files) { row(p, words[1], self.edit.quality) } else { RectF { w: 0.0, h: 0.0, ..self.size } };
        let foot = if low { side.y } else { side.y + side.h - BUTTON_H };
        self.save(p, RectF { y: foot, ..side }, hits);
    }
}

/// The frame at `f` on the preview at `r`, dark outside.
fn draw_frame(p: &mut Painter, r: RectF, f: RectF, line: Rgba) {
    let (right, low) = (f.x + f.w, f.y + f.h);
    for dark in [
        RectF { h: f.y - r.y, ..r },
        RectF { y: low, h: r.y + r.h - low, ..r },
        RectF { y: f.y, h: f.h, w: f.x - r.x, ..r },
        RectF { x: right, y: f.y, w: r.x + r.w - right, h: f.h },
    ] {
        if dark.w > 0.0 && dark.h > 0.0 {
            p.round_rect(dark, 0.0, SHADE);
        }
    }
    p.round_rect_stroke(f, 0.0, 1.0, line);
    let (w, h) = (CORNER.min(f.w / 2.0), CORNER.min(f.h / 2.0));
    let half = CORNER_W / 2.0;
    for (x, y, left, up) in [(f.x, f.y, true, true), (right, f.y, false, true), (f.x, low, true, false), (right, low, false, false)] {
        p.round_rect(RectF { x: if left { x - half } else { x - w }, y: y - half, w: w + half, h: CORNER_W }, half, line);
        p.round_rect(RectF { x: x - half, y: if up { y - half } else { y - h }, w: CORNER_W, h: h + half }, half, line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::crop::WHOLE;
    use crate::panels::PanelId;
    use crate::ui::painter::shot;

    fn form(files: &[&str], to: To) -> Form {
        let kind = if to == To::Pages { Kind::Pdf } else { Kind::Picture };
        Form::new(files.iter().map(|f| f.to_string()).collect(), kind, to)
    }

    #[test]
    fn pages_are_taken_only_when_the_file_has_them() {
        let mut f = form(&["a.pdf"], To::Pages);
        f.field = Field::typed("1-3");
        // Not known yet how many there are.
        assert_eq!(f.answer(), None);
        f.known = Known::Pages(2);
        assert_eq!(f.answer(), None);
        f.known = Known::Pages(3);
        assert_eq!(f.answer(), Some(How::Pages("1-3".into())));
    }

    #[test]
    fn a_picture_that_cannot_be_read_offers_no_save() {
        let mut f = form(&["a.jpg"], To::Edit);
        assert_eq!(f.answer(), Some(How::Edit(Edit::default())));
        f.known = Known::Trouble("no".into());
        assert_eq!(f.answer(), None);
    }

    #[test]
    fn sliders_go_in_steps_from_end_to_end() {
        let bar = RectF { x: 100.0, y: 0.0, w: 90.0, h: 10.0 };
        assert_eq!([0.0, 100.0, 141.0, 190.0, 900.0].map(|x| value_at(bar, x)), [10, 10, 50, 100, 100]);
        assert_eq!((part_of(10), part_of(100)), (0.0, 1.0));
        let mut f = form(&["a.jpg", "b.jpg"], To::Edit);
        f.size = bar;
        assert!(f.press(145.0, 5.0) && f.edit.size == 55);
        f.drag(500.0, 90.0);
        assert_eq!(f.edit.size, 100);
        f.let_go();
        f.drag(100.0, 5.0);
        assert_eq!(f.edit.size, 100);
        // Several pictures have no frame to take hold of.
        assert!(!f.press(10.0, 50.0));
        assert_eq!(f.edit.crop, WHOLE);
    }

    #[test]
    fn quality_is_asked_only_where_a_jpg_comes_out() {
        let of = |v: &[&str]| takes_quality(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(of(&["a.JPG"]) && of(&["a.png", "b.heic"]) && !of(&["a.png", "b.tif"]));
    }

    #[test]
    #[ignore = "draws a picture"]
    fn picture_ask() {
        use crate::i18n::{Lang, set};
        for lang in [Lang::En, Lang::Ar, Lang::De] {
            set(lang);
            let name = |s: &str| format!("ask-{}-{s}", lang.code());
            shot::tab_as(&name("crop"), PanelId::Tools, |p, area, hits| {
                let mut f = form(&["Holiday in the mountains.jpg"], To::Edit);
                f.known = Known::Picture { bmp: shot::landscape(p, 480, 300, 1), size: (4000, 2500), shown: (480, 300) };
                f.edit = Edit { crop: crop::Frame { l: 1500, t: 1000, r: 8000, b: 9000 }, size: 50, quality: 85 };
                f.draw(p, area, hits);
            });
            shot::tab_as(&name("many"), PanelId::Tools, |p, area, hits| form(&["a.jpg", "b.jpg", "c.png"], To::Edit).draw(p, area, hits));
            shot::tab_as(&name("pages"), PanelId::Tools, |p, area, hits| {
                let mut f = form(&["Contract 2026.pdf"], To::Pages);
                (f.known, f.field) = (Known::Pages(12), Field::typed("1-3, 5"));
                f.draw(p, area, hits);
            });
            // The lowest the island can be: nothing may lie on anything else.
            shot::clear(&name("low"), 496, 137, |p| {
                let mut f = form(&["Holiday.jpg"], To::Edit);
                f.known = Known::Picture { bmp: shot::landscape(p, 300, 480, 2), size: (2500, 4000), shown: (300, 480) };
                f.draw(p, RectF { x: 0.0, y: 0.0, w: 496.0, h: 137.0 }, &mut Vec::new());
            });
            shot::clear(&name("low-pages"), 496, 137, |p| {
                let mut f = form(&["Contract.pdf"], To::Pages);
                (f.known, f.field) = (Known::Pages(12), Field::typed("5-9"));
                f.draw(p, RectF { x: 0.0, y: 0.0, w: 496.0, h: 137.0 }, &mut Vec::new());
            });
        }
        set(Lang::En);
    }
}
