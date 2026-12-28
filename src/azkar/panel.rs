//! The Azkar tab: the sections down the right, and one thing to read at a
//! time on a card, with its counter under it.

use windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS;

use super::{Section, arabic_digits, sections};
use crate::config::Rgba;
use crate::events::AppEvent;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const SIDE_W: f32 = 118.0;
const GAP: f32 = 8.0;
const PAD: f32 = 14.0;
const HEAD_H: f32 = 24.0;
const FOOT_H: f32 = 38.0;
const BUTTON_W: f32 = 36.0;
const COUNT_W: f32 = 120.0;
const SIZE: f32 = 23.0;
const STEP: f32 = 40.0;
/// Soft gold, for names and the counter.
const GOLD: Rgba = Rgba(0xE4, 0xC0, 0x74, 0xFF);

#[derive(Clone, Debug, PartialEq)]
pub enum AzkarAction {
    Section(usize),
    Count,
    /// To the next (1) or the one before (-1).
    Step(i32),
}

pub struct AzkarPanel {
    all: Vec<Section>,
    shown: usize,
    item: usize,
    /// How often each item of the shown section has been read.
    done: Vec<u16>,
    scroll: f32,
}

impl Default for AzkarPanel {
    fn default() -> Self {
        let all = sections();
        let done = vec![0; all.first().map_or(0, |s| s.items.len())];
        AzkarPanel { all, shown: 0, item: 0, done, scroll: 0.0 }
    }
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

impl AzkarPanel {
    fn choose(&mut self, i: usize) {
        let Some(s) = self.all.get(i) else { return };
        (self.shown, self.item, self.done, self.scroll) = (i, 0, vec![0; s.items.len()], 0.0);
    }

    fn step(&mut self, by: i32) {
        let last = self.done.len().saturating_sub(1);
        let to = (self.item as i32 + by).clamp(0, last as i32) as usize;
        if to != self.item {
            (self.item, self.scroll) = (to, 0.0);
        }
    }

    /// One more reading; the last one of an item goes on to the next.
    fn count(&mut self) {
        let times = self.all[self.shown].items.get(self.item).map_or(0, |z| z.times);
        let Some(n) = self.done.get_mut(self.item) else { return };
        if *n < times {
            *n += 1;
            if *n == times {
                self.step(1);
            }
        }
    }

    fn side(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let h = r.h / self.all.len().max(1) as f32;
        for (i, s) in self.all.iter().enumerate() {
            let chosen = i == self.shown;
            let row = RectF { y: r.y + i as f32 * h, h, ..r };
            if chosen {
                p.round_rect(row.inset(1.0), 8.0, faint(GOLD, 0x2E));
            }
            let color = if chosen { GOLD } else { theme.subtext };
            let st = TextStyle { size: 11.5, weight: if chosen { 600 } else { 400 }, color, align: Align::Center, ..TextStyle::default() };
            p.text(&s.title, row, &st);
            hits.push(HitRegion { rect: row, action: Action::Azkar(AzkarAction::Section(i)), drag: false });
        }
    }

    fn card(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        p.round_rect(r, 16.0, faint(theme.text, 0x10));
        let Some(z) = self.all[self.shown].items.get(self.item) else { return };
        let done = self.done.get(self.item).copied().unwrap_or(0);
        let (times, many) = (z.times, self.done.len());

        let name = TextStyle { size: 12.0, weight: 600, color: GOLD, align: Align::Center, ..TextStyle::default() };
        p.text(&z.title, RectF { y: r.y + 4.0, h: HEAD_H, ..r }, &name);

        let foot = RectF { y: r.y + r.h - FOOT_H, h: FOOT_H, ..r };
        let alone = many == 1 && times == 1;
        let below = if alone { 8.0 } else { FOOT_H };
        let view = RectF { x: r.x + PAD, y: r.y + HEAD_H + 6.0, w: r.w - 2.0 * PAD, h: r.h - HEAD_H - 6.0 - below };
        if let Some(lines) = p.verses(&z.text, view.w, SIZE, z.quran) {
            let mut m = DWRITE_TEXT_METRICS::default();
            if unsafe { lines.GetMetrics(&mut m) }.is_ok() {
                self.scroll = self.scroll.min(m.height - view.h).max(0.0);
                crate::ui::scroll::report(view, self.scroll, m.height, false, STEP);
                p.push_clip(view);
                // Short ones sit in the middle.
                let y = view.y + ((view.h - m.height) / 2.0).max(0.0) - self.scroll;
                p.draw_lines(&lines, view.x, y, theme.text);
                p.pop_clip();
            }
        }
        hits.push(HitRegion { rect: view, action: Action::Azkar(AzkarAction::Count), drag: false });
        if alone {
            return;
        }

        // Right to left: the one before is on the right, the next on the left.
        let next = RectF { x: foot.x + 8.0, w: BUTTON_W, ..foot };
        let back = RectF { x: foot.x + foot.w - BUTTON_W - 8.0, w: BUTTON_W, ..foot };
        for (cell, glyph, by, can) in [(next, '\u{E76B}', 1, self.item + 1 < many), (back, '\u{E76C}', -1, self.item > 0)] {
            p.icon(glyph, cell, 12.0, if can { theme.text } else { faint(theme.text, 0x40) });
            hits.push(HitRegion { rect: cell, action: Action::Azkar(AzkarAction::Step(by)), drag: false });
        }
        let pill = RectF { x: foot.x + (foot.w - COUNT_W) / 2.0, y: foot.y + 5.0, w: COUNT_W, h: FOOT_H - 11.0 };
        p.round_rect(pill, pill.h / 2.0, faint(GOLD, 0x24));
        let full = done >= times;
        if done > 0 {
            // It fills as it is read, from the right.
            let w = (pill.w * f32::from(done) / f32::from(times)).max(pill.h);
            p.round_rect(RectF { x: pill.x + pill.w - w, w, ..pill }, pill.h / 2.0, faint(GOLD, 0x50));
        }
        let label = if full { "تمّت ✓".to_string() } else { format!("{} من {}", arabic_digits(done), arabic_digits(times)) };
        p.text(&label, pill, &TextStyle { size: 12.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
        hits.push(HitRegion { rect: pill, action: Action::Azkar(AzkarAction::Count), drag: false });
        if many > 1 {
            let st = TextStyle { size: 10.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
            let place = format!("{} / {}", arabic_digits(self.item as u16 + 1), arabic_digits(many as u16));
            p.text(&place, RectF { x: back.x - 56.0, w: 52.0, ..foot }, &st);
        }
    }
}

impl Panel for AzkarPanel {
    fn id(&self) -> PanelId {
        PanelId::Azkar
    }

    fn on_open(&mut self, _ctx: &mut Ctx) {}

    fn on_close(&mut self, _ctx: &mut Ctx) {}

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let side = RectF { x: area.x + area.w - SIDE_W, w: SIDE_W, ..area };
        self.side(p, side, hits);
        self.card(p, RectF { w: area.w - SIDE_W - GAP, ..area }, hits);
    }

    fn on_action(&mut self, a: &Action, _ctx: &mut Ctx) -> bool {
        match a {
            Action::Azkar(AzkarAction::Section(i)) => self.choose(*i),
            Action::Azkar(AzkarAction::Count) => self.count(),
            Action::Azkar(AzkarAction::Step(by)) => self.step(*by),
            _ => return false,
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        let AppEvent::VoiceAzkar(word) = e else { return false };
        let Some(i) = self.all.iter().position(|s| !word.is_empty() && s.title.contains(word)) else { return false };
        self.choose(i);
        true
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, offset: f32) {
        self.scroll = offset;
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        self.scroll = (self.scroll - delta as f32 / 120.0 * STEP).max(0.0);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counting_goes_on_to_the_next_zikr() {
        let mut a = AzkarPanel::default();
        a.count();
        assert_eq!((a.item, a.done[0]), (1, 1));
        a.count();
        a.count();
        assert_eq!((a.item, a.done[1]), (1, 2));
        a.count();
        assert_eq!(a.item, 2);
        a.step(-5);
        assert_eq!(a.item, 0);
        a.choose(2);
        assert_eq!((a.item, a.done.clone()), (0, vec![0; a.all[2].items.len()]));
    }

    #[test]
    #[ignore = "draws a picture"]
    fn picture_azkar() {
        for (name, section, item) in [("tab-azkar", 0, 0), ("tab-azkar-dua", 0, 4), ("tab-azkar-mulk", 8, 0)] {
            let mut a = AzkarPanel::default();
            a.choose(section);
            a.step(item);
            crate::ui::painter::shot::tab_as(name, PanelId::Azkar, |p, area, hits| a.draw(p, area, hits));
        }
    }
}
