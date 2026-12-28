//! The Prayer tab: today's times, the next one marked, and how long until it.
//! It reads what the waiting thread keeps in `data\prayer.json`.

use windows::Win32::System::SystemInformation::GetLocalTime;

use super::Times;
use super::watch::{Saved, saved};
use crate::i18n::{from_the_right, trf};
use crate::config::Rgba;
use crate::events::AppEvent;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const NEXT_W: f32 = 210.0;
const GAP: f32 = 8.0;
const GOLD: Rgba = Rgba(0xE4, 0xC0, 0x74, 0xFF);
const GREEN: Rgba = Rgba(0x3F, 0xB9, 0x84, 0xFF);
const DAY_S: u32 = 24 * 60 * 60;

/// Today's rows: a name, its minute of the day, and whether it is a prayer.
fn rows(t: &Times) -> [(&'static str, u16, bool); 6] {
    [("الفجر", t.fajr, true), ("الشروق", t.sunrise, false), ("الظهر", t.dhuhr, true), ("العصر", t.asr, true), ("المغرب", t.maghrib, true), ("العشاء", t.isha, true)]
}

/// The row of the next prayer at `now` (seconds of the day) and the seconds
/// until it; after the last one, tomorrow's first.
fn next(t: &Times, now: u32) -> (usize, u32) {
    let all = rows(t);
    let at = |m: u16| u32::from(m) * 60;
    match all.iter().position(|r| r.2 && at(r.1) > now) {
        Some(i) => (i, at(all[i].1) - now),
        None => (0, DAY_S - now + at(all[0].1)),
    }
}

/// The next prayer's name and the seconds until it.
pub fn upcoming(times: &Times, now: u32) -> (&'static str, u32) {
    let (i, left) = next(times, now);
    (rows(times)[i].0, left)
}

fn clock(minute: u16) -> String {
    let (h, m) = (minute / 60, minute % 60);
    format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "ص" } else { "م" })
}

fn countdown(s: u32) -> String {
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// The name of row `i` in the language shown.
fn spoken(i: usize) -> &'static str {
    let (latin, arabic) = [("Fajr", "الفجر"), ("Sunrise", "الشروق"), ("Dhuhr", "الظهر"), ("Asr", "العصر"), ("Maghrib", "المغرب"), ("Isha", "العشاء")][i];
    if from_the_right() { arabic } else { latin }
}

/// The next prayer and how long until it, for a spoken question.
pub fn next_in_words() -> Option<String> {
    let s = saved()?;
    let t = unsafe { GetLocalTime() };
    let now = u32::from(t.wHour) * 3600 + u32::from(t.wMinute) * 60 + u32::from(t.wSecond);
    let (i, left) = next(&s.times, now);
    let (_, minute, _) = rows(&s.times)[i];
    let (h, m) = (left / 3600, left / 60 % 60);
    let wait = if h > 0 { trf("{} h {} min", &[&h, &m]) } else { trf("{} min", &[&m]) };
    let at = if from_the_right() { clock(minute) } else { format!("{}:{:02}", minute / 60, minute % 60) };
    Some(trf("{} at {}, {} left", &[&spoken(i), &at, &wait]))
}

#[derive(Default)]
pub struct PrayerPanel {
    saved: Option<Saved>,
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

impl PrayerPanel {
    fn draw_at(&self, p: &mut Painter, area: RectF, now: u32) {
        let theme = p.theme.clone();
        let Some(s) = &self.saved else {
            let st = TextStyle { size: 13.0, color: theme.subtext, align: Align::Center, ellipsis: false, ..TextStyle::default() };
            p.text("افتح الإعدادات، صفحة «مواقيت الصلاة»، وفعّلها واختار مدينتك", area.inset(20.0), &st);
            return;
        };
        let (coming, left) = next(&s.times, now);
        let all = rows(&s.times);

        let card = RectF { x: area.x + area.w - NEXT_W, w: NEXT_W, ..area };
        p.round_rect(card, 16.0, faint(GREEN, 0x30));
        // A large faint crescent behind the words.
        p.icon('\u{E708}', RectF { x: card.x + 6.0, y: card.y + 6.0, w: 90.0, h: 90.0 }, 72.0, faint(GOLD, 0x24));
        let line = |y: f32, h: f32| RectF { x: card.x, y: card.y + y, w: card.w, h };
        let centred = |size, weight, color| TextStyle { size, weight, color, align: Align::Center, ..TextStyle::default() };
        p.text("الصلاة القادمة", line(14.0, 18.0), &centred(12.0, 600, GOLD));
        p.text(all[coming].0, line(36.0, 34.0), &centred(24.0, 700, theme.text));
        p.text(&countdown(left), line(72.0, 40.0), &TextStyle { mono: true, ..centred(30.0, 700, theme.text) });
        p.text(&clock(all[coming].1), line(116.0, 18.0), &centred(12.0, 400, theme.subtext));
        p.text(&s.hijri, line(area.h - 46.0, 18.0), &centred(12.0, 600, theme.text));
        p.text(s.place.split('|').next().unwrap_or(""), line(area.h - 26.0, 16.0), &centred(11.0, 400, theme.subtext));

        let list = RectF { w: area.w - NEXT_W - GAP, ..area };
        let h = list.h / all.len() as f32;
        for (i, (name, minute, prayer)) in all.iter().enumerate() {
            let row = RectF { y: list.y + i as f32 * h, h, ..list };
            if i == coming {
                p.round_rect(row.inset(1.0), 9.0, faint(GREEN, 0x3C));
            }
            // What is over, and the sunrise, stand back.
            let dim = !prayer || (i != coming && u32::from(*minute) * 60 <= now);
            let color = if dim { theme.subtext } else { theme.text };
            let weight = if i == coming { 700 } else { 500 };
            let inner = RectF { x: row.x + 14.0, w: row.w - 28.0, ..row };
            p.text(name, inner, &TextStyle { size: 13.0, weight, color, align: Align::Right, ..TextStyle::default() });
            p.text(&clock(*minute), inner, &TextStyle { size: 12.5, weight, color, align: Align::Left, ..TextStyle::default() });
        }
    }
}

impl Panel for PrayerPanel {
    fn id(&self) -> PanelId {
        PanelId::Prayer
    }

    fn on_open(&mut self, _ctx: &mut Ctx) {
        self.saved = saved();
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {}

    fn draw(&mut self, p: &mut Painter, area: RectF, _hits: &mut Vec<HitRegion>) {
        let t = unsafe { GetLocalTime() };
        self.draw_at(p, area, u32::from(t.wHour) * 3600 + u32::from(t.wMinute) * 60 + u32::from(t.wSecond));
    }

    fn on_action(&mut self, _a: &Action, _ctx: &mut Ctx) -> bool {
        false
    }

    fn on_event(&mut self, _e: &AppEvent, _ctx: &mut Ctx) -> bool {
        false
    }

    /// The countdown's seconds.
    fn tick_ms(&self) -> Option<u32> {
        self.saved.as_ref().map(|_| 1000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: Times = Times { fajr: 314, sunrise: 407, dhuhr: 714, asr: 881, maghrib: 1020, isha: 1103 };

    #[test]
    fn the_next_prayer_skips_the_sunrise_and_goes_round() {
        assert_eq!(next(&DAY, 0), (0, 314 * 60));
        assert_eq!(next(&DAY, 320 * 60), (2, (714 - 320) * 60));
        assert_eq!(next(&DAY, 1103 * 60), (0, DAY_S - 1103 * 60 + 314 * 60));
    }

    #[test]
    fn times_are_written_as_read() {
        assert_eq!((clock(0), clock(714), clock(1103)), ("12:00 ص".into(), "11:54 ص".into(), "6:23 م".into()));
        assert_eq!(countdown(2 * 3600 + 14 * 60 + 7), "2:14:07");
    }

    #[test]
    #[ignore = "draws a picture"]
    fn picture_prayer() {
        let saved = Saved { place: "Cairo|Egypt|5".into(), day: 0, times: DAY, hijri: "١٢ رجب ١٤٤٨".into() };
        let panel = PrayerPanel { saved: Some(saved) };
        crate::ui::painter::shot::tab(PanelId::Prayer, |p, area, _| panel.draw_at(p, area, 578 * 60 + 13));
    }
}
