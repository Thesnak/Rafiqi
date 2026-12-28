//! The card that comes down with a verse, a dhikr, the adhan or a reminder of
//! azkar, with a line under it that runs out as its time does.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use serde::Deserialize;
use windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS;

use crate::config::Rgba;
use crate::layout::RectF;
use crate::popups::PopupKind;
use crate::ui::painter::{Align, Painter, TextStyle};

/// How long one stays.
pub const CARD_MS: u64 = 20_000;
const GOLD: Rgba = Rgba(0xE4, 0xC0, 0x74, 0xFF);

#[derive(Deserialize)]
struct Verse {
    source: String,
    text: String,
}

const SHORT: [&str; 8] = [
    "سبحان الله وبحمده، سبحان الله العظيم",
    "لا حول ولا قوة إلا بالله",
    "أستغفر الله وأتوب إليه",
    "اللهم صلِّ وسلِّم على نبينا محمد",
    "سبحان الله، والحمد لله، ولا إله إلا الله، والله أكبر",
    "اللهم أعنِّي على ذكرك وشكرك وحسن عبادتك",
    "يا حي يا قيوم برحمتك أستغيث",
    "رضيت بالله ربًا، وبالإسلام دينًا، وبمحمد ﷺ نبيًا",
];

/// The `n`th verse, or the `n`th dhikr; round again after the last.
pub fn pick(ayah: bool, n: usize) -> PopupKind {
    if ayah {
        let all: Vec<Verse> = serde_json::from_str(include_str!("../../res/quran/reminders.json")).unwrap_or_default();
        if let Some(v) = all.get(n % all.len().max(1)) {
            return PopupKind::Dhikr { ayah: true, text: format!("﴿ {} ﴾", v.text), source: v.source.clone() };
        }
    }
    PopupKind::Dhikr { ayah: false, text: SHORT[n % SHORT.len()].into(), source: String::new() }
}

/// Verses and azkar turn about.
pub fn next(turn: usize) -> PopupKind {
    pick(turn % 2 == 0, turn / 2)
}

/// How much of the showing card's time is left, in thousandths.
static LEFT: AtomicU32 = AtomicU32::new(1000);

/// How long the showing card stays in all: longer for an adhan being played.
static TOTAL: AtomicU64 = AtomicU64::new(CARD_MS);

pub fn set_total(ms: u64) {
    TOTAL.store(ms.max(1), Ordering::Relaxed);
}

pub fn set_left(ms: u64) {
    let total = TOTAL.load(Ordering::Relaxed);
    LEFT.store((ms.min(total) * 1000 / total) as u32, Ordering::Relaxed);
}

/// `label` names it in the corner; a verse (`ayah`) gets the Mushaf's letters.
pub fn draw(p: &mut Painter, r: RectF, label: &str, ayah: bool, text: &str, source: &str) {
    let theme = p.theme.clone();
    let faint = |c: Rgba, a| Rgba(c.0, c.1, c.2, a);

    let badge = RectF { x: r.x + r.w - 76.0, y: r.y + 10.0, w: 60.0, h: 22.0 };
    p.round_rect(badge, 11.0, faint(GOLD, 0x26));
    p.icon('\u{E708}', RectF { x: badge.x + badge.w - 24.0, w: 18.0, ..badge }, 11.0, GOLD);
    let st = TextStyle { size: 12.0, weight: 600, color: GOLD, align: Align::Center, ..TextStyle::default() };
    p.text(label, RectF { w: badge.w - 18.0, ..badge }, &st);
    p.icon('\u{E711}', RectF { x: r.x + 14.0, y: r.y + 10.0, w: 22.0, h: 22.0 }, 10.0, theme.subtext);

    let under = if source.is_empty() { 14.0 } else { 34.0 };
    let body = RectF { x: r.x + 24.0, y: r.y + 34.0, w: r.w - 48.0, h: r.h - 34.0 - under };
    // As large as fits.
    let mut size = if ayah { 30.0 } else { 40.0 };
    while size >= 16.0 {
        let Some(lines) = p.verses(text, body.w, size, ayah) else { break };
        if ayah {
            p.ornaments(&lines, text, GOLD);
        }
        let mut m = DWRITE_TEXT_METRICS::default();
        if unsafe { lines.GetMetrics(&mut m) }.is_err() {
            break;
        }
        if m.height <= body.h || size <= 16.0 {
            p.push_clip(body);
            p.draw_lines(&lines, body.x, body.y + ((body.h - m.height) / 2.0).max(0.0), theme.text);
            p.pop_clip();
            break;
        }
        size -= 2.0;
    }
    if !source.is_empty() {
        let st = TextStyle { size: 11.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
        p.text(source, RectF { y: r.y + r.h - 32.0, h: 18.0, ..r }, &st);
    }
    let track = RectF { x: r.x + 30.0, y: r.y + r.h - 10.0, w: r.w - 60.0, h: 3.0 };
    p.round_rect(track, 1.5, faint(theme.text, 0x1C));
    let w = track.w * LEFT.load(Ordering::Relaxed) as f32 / 1000.0;
    if w >= 3.0 {
        p.round_rect(RectF { x: track.x + track.w - w, w, ..track }, 1.5, GOLD);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verses_and_azkar_turn_about() {
        let ayah = |k: PopupKind| matches!(k, PopupKind::Dhikr { ayah: true, .. });
        assert!(ayah(next(0)) && !ayah(next(1)) && ayah(next(2)));
        assert_eq!(pick(true, 0), pick(true, 10));
        assert_eq!(pick(false, 1), pick(false, 9));
    }

    #[test]
    #[ignore = "draws a picture"]
    fn picture_cards() {
        set_left(CARD_MS * 2 / 3);
        for (name, k) in [("card-ayah", pick(true, 0)), ("card-long", pick(true, 4)), ("card-dhikr", pick(false, 4))] {
            let r = RectF { x: 0.0, y: 0.0, w: 520.0, h: 180.0 };
            crate::ui::painter::shot::take(name, 520, 180, |p| crate::popups::draw(p, r, &k));
        }
    }
}
