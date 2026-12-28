//! How the ring looks: slices with an icon above their words, around a hub.

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS;

use super::layout::{SIZE, room, slice, slot_centre};
use crate::config::Rgba;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::tools::convert::To;
use crate::ui::painter::{Align, Painter, TextStyle};

/// Sizes (DIP). A slice's icon, the space under it, and its words, as large as
/// they fit.
const ICON: f32 = 18.0;
const ICON_GAP: f32 = 4.0;
const LABEL_TEXT: [f32; 3] = [11.0, 10.0, 9.0];
/// The hub, and the places of what is on it, from the middle.
const HUB_R: f32 = 34.0;
const CLOSE_SIZE: f32 = 14.0;
const CLOSE_GLYPH: char = '\u{E711}';
const CLOSE_UP: f32 = 13.0;
const TAB_TEXT: f32 = 10.0;
const TAB_AT: f32 = 4.0;
const DOTS_AT: f32 = 18.0;
const DOT_R: f32 = 2.0;
const DOT_STEP: f32 = 9.0;

/// How strong the text's colour is on what rests, on the hub, on the rim, and
/// on the dot of a face that is down.
const REST: u8 = 0x14;
const HUB: u8 = 0x10;
const RIM: u8 = 0x24;
const DOT: u8 = 0x50;

/// Dark on a light colour, white on a dark one.
fn ink_on(c: Rgba) -> Rgba {
    let lum = 0.299 * f32::from(c.0) + 0.587 * f32::from(c.1) + 0.114 * f32::from(c.2);
    if lum >= 140.0 { Rgba(0x1C, 0x1C, 0x1E, 0xFF) } else { Rgba(0xFF, 0xFF, 0xFF, 0xFF) }
}

/// The icon of what a choice makes or does.
fn glyph(to: To) -> char {
    match to {
        To::Png | To::Jpg | To::Bmp | To::Tiff => '\u{EB9F}',
        To::Pdf => '\u{EA90}',
        To::Docx => '\u{E8A5}',
        To::Rtf => '\u{E8D2}',
        To::Txt => '\u{E8E4}',
        To::Xlsx => '\u{E80A}',
        To::Csv => '\u{E8FD}',
        To::Pptx => '\u{E786}',
        To::Mp4 => '\u{E714}',
        To::Mp4Small => '\u{E8B2}',
        To::Mp3 => '\u{E8D6}',
        To::M4a => '\u{EC4F}',
        To::Wav => '\u{E9D9}',
        To::Flac => '\u{E90B}',
        // A small square in a large one, and arrows that press together.
        To::Half => '\u{E744}',
        To::Smaller => '\u{E73F}',
        To::Gray => '\u{E7A1}',
        // An eraser.
        To::Clean => '\u{E75C}',
        To::Edit => '\u{E7A8}',
        // Two lines into one, a page and a list with ticks.
        To::Merge => '\u{EA3C}',
        To::Split => '\u{E7C3}',
        To::Pages => '\u{E762}',
        To::Gif => '\u{F4A9}',
        To::Zip => '\u{F012}',
    }
}

/// How the words of a slice are set.
struct Words {
    style: TextStyle,
    w: f32,
    h: f32,
}

/// The top of an icon with words `h` high under it, from the slot's centre.
fn top_of(h: f32) -> f32 {
    -(ICON + ICON_GAP + h) / 2.0
}

fn label_style(size: f32, single: bool) -> TextStyle {
    TextStyle { size, weight: 600, align: Align::Center, ellipsis: single, ..TextStyle::default() }
}

/// The largest style in which `s` stays whole under its icon in slice `i`, on
/// two lines at most. `None`: not even the smallest.
fn fit(p: &Painter, s: &str, i: usize, count: usize) -> Option<Words> {
    for size in LABEL_TEXT {
        for lines in [1, 2] {
            let style = label_style(size, lines == 1);
            let (mut line, mut m) = (DWRITE_TEXT_METRICS::default(), DWRITE_TEXT_METRICS::default());
            // SAFETY: plain queries of the layouts.
            unsafe {
                p.lines(s, f32::MAX, &style)?.GetMetrics(&mut line).ok()?;
                let h = (lines as f32 * line.height).ceil();
                let w = room(i, count, top_of(h) + ICON + ICON_GAP, h);
                let set = p.lines(s, w, &style)?;
                set.GetMetrics(&mut m).ok()?;
                // A word wider than the line would be broken in two.
                if m.lineCount <= lines && set.DetermineMinWidth().ok()? <= w {
                    return Some(Words { style, w, h });
                }
            }
        }
    }
    None
}

/// The ring's content, `SIZE` DIP square; `on` is the choice under the pointer.
/// `face` of `faces` is up; with more than one, Tab turns to the next.
pub fn draw(p: &mut Painter, choices: &[To], on: Option<usize>, face: usize, faces: usize) {
    let (text, subtext, accent) = (p.theme.text, p.theme.subtext, p.theme.accent);
    let tint = |alpha| Rgba(text.0, text.1, text.2, alpha);
    let middle = SIZE / 2.0;
    for (i, to) in choices.iter().enumerate() {
        let (back, ink) = if on == Some(i) { (accent, ink_on(accent)) } else { (tint(REST), text) };
        let shape: Vec<Vector2> = slice(i, choices.len()).into_iter().map(|v| Vector2 { x: middle + v.x, y: middle + v.y }).collect();
        p.fill_polygon(&shape, back);
        let label = to.label();
        let words = fit(p, label, i, choices.len()).unwrap_or_else(|| {
            let (style, h) = (label_style(LABEL_TEXT[2], true), 1.5 * LABEL_TEXT[2]);
            Words { style, w: room(i, choices.len(), top_of(h) + ICON + ICON_GAP, h), h }
        });
        let (dx, dy) = slot_centre(i, choices.len());
        let (x, y) = (middle + dx, middle + dy + top_of(words.h));
        p.icon(glyph(*to), RectF { x: x - ICON, y, w: 2.0 * ICON, h: ICON }, ICON, ink);
        let place = RectF { x: x - words.w / 2.0, y: y + ICON + ICON_GAP, w: words.w, h: words.h };
        p.text(label, place, &TextStyle { color: ink, ..words.style });
    }
    p.circle(middle, middle, HUB_R, tint(HUB));
    let up = if faces > 1 { CLOSE_UP } else { 0.0 };
    let close = RectF { x: middle - CLOSE_SIZE, y: middle - up - CLOSE_SIZE, w: 2.0 * CLOSE_SIZE, h: 2.0 * CLOSE_SIZE };
    p.icon(CLOSE_GLYPH, close, CLOSE_SIZE, subtext);
    if faces > 1 {
        let st = TextStyle { size: TAB_TEXT, color: subtext, align: Align::Center, ..TextStyle::default() };
        let h = 1.5 * TAB_TEXT;
        p.text(tr("Tab"), RectF { x: middle - HUB_R, y: middle + TAB_AT - h / 2.0, w: 2.0 * HUB_R, h }, &st);
        let first = middle - DOT_STEP * (faces - 1) as f32 / 2.0;
        for n in 0..faces {
            p.circle(first + DOT_STEP * n as f32, middle + DOTS_AT, DOT_R, if n == face { text } else { tint(DOT) });
        }
    }
    p.round_rect_stroke(RectF { x: 0.0, y: 0.0, w: SIZE, h: SIZE }, middle, 1.0, tint(RIM));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::painter::{has_glyph, shot};

    const ALL: [To; 27] = [
        To::Png,
        To::Jpg,
        To::Pdf,
        To::Bmp,
        To::Tiff,
        To::Mp4,
        To::Mp4Small,
        To::Mp3,
        To::M4a,
        To::Wav,
        To::Flac,
        To::Docx,
        To::Rtf,
        To::Txt,
        To::Xlsx,
        To::Csv,
        To::Pptx,
        To::Half,
        To::Smaller,
        To::Gray,
        To::Clean,
        To::Edit,
        To::Merge,
        To::Split,
        To::Pages,
        To::Gif,
        To::Zip,
    ];

    #[test]
    fn every_choice_has_an_icon() {
        for to in ALL {
            // In Windows 11's icon font, and in Windows 10's.
            assert_eq!(has_glyph(glyph(to)), (true, true), "{to:?}");
        }
        assert_eq!(has_glyph('\u{E9EC}'), (false, false));
    }

    /// Every language file, as it is in the source.
    const WORDS: [(&str, &str); 12] = [
        ("ar", include_str!("../i18n/lang/ar.txt")),
        ("de", include_str!("../i18n/lang/de.txt")),
        ("es", include_str!("../i18n/lang/es.txt")),
        ("fr", include_str!("../i18n/lang/fr.txt")),
        ("hi", include_str!("../i18n/lang/hi.txt")),
        ("ja", include_str!("../i18n/lang/ja.txt")),
        ("ko", include_str!("../i18n/lang/ko.txt")),
        ("pt-BR", include_str!("../i18n/lang/pt-BR.txt")),
        ("ru", include_str!("../i18n/lang/ru.txt")),
        ("tr", include_str!("../i18n/lang/tr.txt")),
        ("vi", include_str!("../i18n/lang/vi.txt")),
        ("zh-CN", include_str!("../i18n/lang/zh-CN.txt")),
    ];

    #[test]
    fn no_word_is_cut_in_any_language() {
        // The rings there are: pictures, films, sounds, documents, and the tools.
        let rings: [&[&str]; 9] = [
            &["PNG", "JPG", "PDF", "TIFF", "BMP"],
            &["MP4", "MP4 720p", "MP3", "WAV"],
            &["MP3", "M4A", "WAV", "FLAC"],
            &["PDF", "Word", "Text", "RTF", "JPG", "PNG"],
            &["PDF", "PowerPoint", "JPG", "PNG"],
            &["Half size", "Smaller file", "Black and white", "No photo details", "Crop and size", "ZIP"],
            &["Choose pages", "Page by page", "ZIP"],
            &["One PDF", "Page by page", "ZIP"],
            &["GIF", "ZIP"],
        ];
        shot::drawn(&shot::device(), (8, 8), 1.0, (0, 0), Rgba(0, 0, 0, 0xFF), |p| {
            let mut cut = Vec::new();
            for (code, text) in WORDS.into_iter().chain([("en", "")]) {
                let all = crate::i18n::parse(text);
                for ring in rings {
                    for (i, key) in ring.iter().enumerate() {
                        let words = all.get(key).unwrap_or(key);
                        if fit(p, words, i, ring.len()).is_none() {
                            cut.push(format!("{code}: {words}"));
                        }
                    }
                }
            }
            assert!(cut.is_empty(), "{cut:#?}");
            // And one that can't fit says so.
            assert!(fit(p, "Donaudampfschifffahrtsgesellschaft", 0, 5).is_none());
        });
    }
}
