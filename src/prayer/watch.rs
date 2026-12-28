//! The thread that waits for the next prayer popup, while it is switched on.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use windows::Win32::System::SystemInformation::GetLocalTime;

use super::{Times, due, events, parse};
use crate::calendar::dates::Day;
use crate::config::PrayerCfg;
use crate::events::{AppEvent, EventSender};
use crate::net::{Net, url_encode};
use crate::{kept, log};

/// How often the clock is looked at, at least.
const LOOK: Duration = Duration::from_secs(30);
/// How long after a failed fetch the next is made.
const RETRY: Duration = Duration::from_secs(300);
const DAY_MIN: i64 = 24 * 60;

/// Counts changes of the settings: a thread of an older count ends.
static RUN: AtomicU64 = AtomicU64::new(0);
static SET: Mutex<Option<PrayerCfg>> = Mutex::new(None);

#[derive(Serialize, Deserialize)]
pub struct Saved {
    pub place: String,
    pub day: i64,
    pub times: Times,
    /// Today's Hijri date, in Arabic.
    #[serde(default)]
    pub hijri: String,
}

fn file() -> std::path::PathBuf {
    crate::config::data_dir().join("prayer.json")
}

/// What was last fetched.
pub fn saved() -> Option<Saved> {
    kept::load(&file())
}

/// What the kept times are for.
pub fn place(cfg: &PrayerCfg) -> String {
    format!("{}|{}|{}", cfg.city.trim(), cfg.country.trim(), cfg.method)
}

fn url(cfg: &PrayerCfg, day: Day) -> String {
    format!(
        "https://api.aladhan.com/v1/timingsByCity/{:02}-{:02}-{}?city={}&country={}&method={}",
        day.day,
        day.month,
        day.year,
        url_encode(cfg.city.trim()),
        url_encode(cfg.country.trim()),
        cfg.method
    )
}

/// "١٢ رجب ١٤٤٨" from the answer's own Hijri date.
fn hijri(v: &serde_json::Value) -> String {
    let h = &v["data"]["date"]["hijri"];
    let digits = |s: &serde_json::Value| s.as_str().and_then(|s| s.parse().ok()).map(crate::azkar::arabic_digits);
    match (digits(&h["day"]), h["month"]["ar"].as_str(), digits(&h["year"])) {
        (Some(d), Some(m), Some(y)) => format!("{d} {m} {y}"),
        _ => String::new(),
    }
}

fn fetch(cfg: &PrayerCfg, day: Day) -> Option<(Times, String)> {
    let answer = Net::new().and_then(|n| n.json(&url(cfg, day)));
    match answer {
        Ok(v) => v.as_ref().and_then(|v| Some((parse(v)?, hijri(v)))),
        Err(e) => {
            log::debug(&format!("prayer times: {e}"));
            None
        }
    }
}

/// Starts, stops or restarts the waiting when the settings changed.
pub fn watch(cfg: &PrayerCfg, tx: &EventSender) {
    let mut set = SET.lock().unwrap_or_else(|e| e.into_inner());
    // The sound's settings don't restart it: that would say the last popup again.
    let times = |c: &PrayerCfg| (c.enabled, c.city.clone(), c.country.clone(), c.method);
    if set.as_ref().map(times) == Some(times(cfg)) {
        return;
    }
    *set = Some(cfg.clone());
    let run = RUN.fetch_add(1, Ordering::Relaxed) + 1;
    // A test's app never goes online.
    if cfg!(test) || !cfg.enabled || cfg.city.trim().is_empty() || cfg.country.trim().is_empty() {
        return;
    }
    let (cfg, tx) = (cfg.clone(), tx.clone());
    crate::net::spawn("prayer", move || wait(run, &cfg, &tx));
}

fn wait(run: u64, cfg: &PrayerCfg, tx: &EventSender) {
    let file = file();
    let place = place(cfg);
    let mut saved = kept::load::<Option<Saved>>(&file).filter(|s| s.place == place);
    let mut tried: Option<Instant> = None;
    let mut said = crate::calendar::remind::now() - super::LATE - 1;
    while RUN.load(Ordering::Relaxed) == run {
        let today = Day::today();
        if saved.as_ref().is_none_or(|s| s.day != today.number() || s.hijri.is_empty()) && tried.is_none_or(|t| t.elapsed() >= RETRY) {
            tried = Some(Instant::now());
            if let Some((times, hijri)) = fetch(cfg, today) {
                let new = Saved { place: place.clone(), day: today.number(), times, hijri };
                if let Err(e) = kept::save(&file, &new) {
                    log::debug(&format!("keeping the prayer times failed: {e}"));
                }
                saved = Some(new);
            }
        }
        // Yesterday's times do until today's arrive: they differ by a minute or so.
        if let Some(s) = &saved
            && RUN.load(Ordering::Relaxed) == run
        {
            let now = crate::calendar::remind::now();
            let start = today.number() * DAY_MIN;
            let list: Vec<_> = events(&s.times, today.weekday() == 4).into_iter().map(|(m, k)| (start + i64::from(m), k)).collect();
            for kind in due(&list, said, now) {
                tx.send(AppEvent::Prayer(kind));
            }
            said = now;
        }
        let t = unsafe { GetLocalTime() };
        let to_minute = Duration::from_millis(crate::taskbar::clock::ms_to_next_minute(t.wSecond, t.wMilliseconds).into());
        std::thread::sleep(to_minute.min(LOOK));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hijri_date_is_written_in_arabic() {
        let v = serde_json::json!({"data": {"date": {"hijri": {"day": "12", "month": {"ar": "رَجَب"}, "year": "1448"}}}});
        assert_eq!(hijri(&v), "١٢ رَجَب ١٤٤٨");
        assert_eq!(hijri(&serde_json::json!({})), "");
    }

    #[test]
    fn the_place_is_percent_encoded() {
        let cfg = PrayerCfg { enabled: true, city: " New Cairo ".into(), country: "مصر".into(), method: 5, adhan_sound: String::new(), adhan_volume: 80 };
        let got = url(&cfg, Day { year: 2026, month: 3, day: 7 });
        assert_eq!(got, "https://api.aladhan.com/v1/timingsByCity/07-03-2026?city=New%20Cairo&country=%D9%85%D8%B5%D8%B1&method=5");
    }
}
