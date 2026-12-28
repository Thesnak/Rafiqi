//! Prayer times and azkar: today's times from api.aladhan.com, kept in
//! `data\prayer.json`, and a popup said when each is due. Only the city, the
//! country and the calculation method are sent. Nothing runs while it is off.

pub mod panel;
pub mod sound;
mod watch;

/// Today's times as last fetched.
pub fn saved_times() -> Option<Times> {
    watch::saved().map(|s| s.times)
}

/// Today's times and Hijri date for the place in the settings; `None` until
/// they have come.
pub fn today(cfg: &crate::config::PrayerCfg) -> Option<(Times, String)> {
    watch::saved().filter(|s| s.place == watch::place(cfg)).map(|s| (s.times, s.hijri))
}

pub use sound::{play, playing, stop};

pub use watch::watch;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A popup later than this is not said: the PC was off or asleep.
const LATE: i64 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prayer {
    Fajr,
    Dhuhr,
    Asr,
    Maghrib,
    Isha,
}

impl Prayer {
    fn name(self) -> &'static str {
        match self {
            Prayer::Fajr => "الفجر",
            Prayer::Dhuhr => "الظهر",
            Prayer::Asr => "العصر",
            Prayer::Maghrib => "المغرب",
            Prayer::Isha => "العشاء",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Before(Prayer),
    Adhan(Prayer),
    After(Prayer),
    Morning,
    Evening,
    Duha,
    Sleep,
    /// Fridays only: Al-Kahf, and getting ready for the Friday prayer.
    Kahf,
    Jumua,
    /// Only asked for from the Rafiqi tab.
    Hello,
    Cheer,
    /// Now and then, when the user wants it: a glass of water, a short rest.
    Water,
    Rest,
    /// A verse or a dhikr card, shown now.
    Ayah,
    Zikr,
}

/// One day's times, in minutes since midnight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Times {
    pub fajr: u16,
    pub sunrise: u16,
    pub dhuhr: u16,
    pub asr: u16,
    pub maghrib: u16,
    pub isha: u16,
}

/// "05:17" or "05:17 (EET)".
fn minutes(s: &str) -> Option<u16> {
    let (h, m) = s.split_whitespace().next()?.split_once(':')?;
    let (h, m) = (h.parse::<u16>().ok()?, m.parse::<u16>().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// The service's answer; `None` unless every time is there and readable.
pub fn parse(v: &Value) -> Option<Times> {
    let t = v.get("data")?.get("timings")?;
    let at = |key: &str| t.get(key).and_then(Value::as_str).and_then(minutes);
    Some(Times { fajr: at("Fajr")?, sunrise: at("Sunrise")?, dhuhr: at("Dhuhr")?, asr: at("Asr")?, maghrib: at("Maghrib")?, isha: at("Isha")? })
}

/// Every popup of a day, earliest first.
pub fn events(t: &Times, friday: bool) -> Vec<(u16, Kind)> {
    let prayers = [(Prayer::Fajr, t.fajr), (Prayer::Dhuhr, t.dhuhr), (Prayer::Asr, t.asr), (Prayer::Maghrib, t.maghrib), (Prayer::Isha, t.isha)];
    let mut out: Vec<(u16, Kind)> = prayers
        .into_iter()
        .flat_map(|(p, at)| [(at.saturating_sub(10), Kind::Before(p)), (at, Kind::Adhan(p)), (at + 15, Kind::After(p))])
        .collect();
    out.push((t.sunrise + 5, Kind::Morning));
    out.push((t.asr + 35, Kind::Evening));
    out.push((t.sunrise + 20, Kind::Duha));
    out.push((t.isha + 75, Kind::Sleep));
    if friday {
        out.push((t.fajr + 90, Kind::Kahf));
        out.push((t.dhuhr.saturating_sub(45), Kind::Jumua));
    }
    out.sort_by_key(|(at, _)| *at);
    out
}

/// What came due since `after`, up to `now`, leaving out what is too late.
pub fn due(list: &[(i64, Kind)], after: i64, now: i64) -> Vec<Kind> {
    list.iter().filter(|(at, _)| *at > after && *at <= now && now - at <= LATE).map(|(_, k)| *k).collect()
}

/// The next prayer after `now` (minutes since midnight), and how long till it.
pub fn next(t: &Times, now: u16) -> (Prayer, u16) {
    [(Prayer::Fajr, t.fajr), (Prayer::Dhuhr, t.dhuhr), (Prayer::Asr, t.asr), (Prayer::Maghrib, t.maghrib), (Prayer::Isha, t.isha)]
        .into_iter()
        .find(|(_, at)| *at > now)
        .map_or((Prayer::Fajr, t.fajr + 24 * 60 - now), |(p, at)| (p, at - now))
}

/// "باقي ساعة و٥ دقيقة على أذان العصر"
fn wait_text(p: Prayer, minutes: u16) -> String {
    let n = |n: u16| crate::azkar::arabic_digits(n.into());
    let (h, m) = (minutes / 60, minutes % 60);
    let long = match (h, m) {
        (0, m) => format!("{} دقيقة", n(m)),
        (h, 0) => format!("{} ساعة", n(h)),
        (h, m) => format!("{} ساعة و{} دقيقة", n(h), n(m)),
    };
    format!("باقي {long} على أذان {}", p.name())
}

/// What a click on him says, while prayer times are on.
fn until_next() -> Option<String> {
    let t = saved_times()?;
    let now = crate::calendar::remind::now().rem_euclid(24 * 60) as u16;
    let (p, wait) = next(&t, now);
    Some(wait_text(p, wait))
}

/// How long he sleeps from now on: until a little before the dawn prayer.
pub fn night_ms() -> Option<u64> {
    let t = saved_times()?;
    let now = crate::calendar::remind::now().rem_euclid(24 * 60) as u64;
    Some((u64::from(t.fajr) + 24 * 60 - 20).saturating_sub(now) % (24 * 60) * 60_000)
}

/// The word in the card's corner.
pub fn label(k: Kind) -> &'static str {
    match k {
        Kind::Before(_) | Kind::Adhan(_) => "أذان",
        Kind::After(_) | Kind::Morning | Kind::Evening | Kind::Sleep | Kind::Zikr => "ذكر",
        Kind::Ayah => "آية",
        Kind::Duha | Kind::Kahf | Kind::Jumua | Kind::Hello | Kind::Cheer | Kind::Water | Kind::Rest => "تذكير",
    }
}

/// The popup's two lines.
pub fn text(k: Kind) -> (String, String) {
    match k {
        Kind::Before(p) => (format!("باقي ١٠ دقايق على أذان {}", p.name()), "جهّز نفسك للوضوء".into()),
        Kind::Adhan(p) => (format!("حان الآن موعد أذان {}", p.name()), "قوم صلّي".into()),
        Kind::After(p) => (format!("أذكار بعد صلاة {}", p.name()), "استغفر ٣، وسبّح واحمد ٣٣ وكبّر ٣٤".into()),
        Kind::Morning => ("أذكار الصباح".into(), "أصبحنا وأصبح الملك لله".into()),
        Kind::Evening => ("أذكار المساء".into(), "أمسينا وأمسى الملك لله".into()),
        Kind::Duha => ("صلاة الضحى".into(), "الشمس ارتفعت، ركعتين".into()),
        Kind::Sleep => ("قبل النوم".into(), "سورة الملك وآية الكرسي والمعوذات".into()),
        Kind::Kahf => ("النهارده الجمعة".into(), "سورة الكهف والصلاة على النبي ﷺ".into()),
        Kind::Hello => (crate::rafiqi::hello(), until_next().unwrap_or_else(|| "أنا رفيقك، معاك طول اليوم".into())),
        Kind::Water => ("اشرب كوباية مياه".into(), "جسمك محتاجها".into()),
        Kind::Rest => ("خد استراحة".into(), "بصّ بعيد ٢٠ ثانية، وقوم اتمطّى شوية".into()),
        Kind::Cheer => ("برافو عليك!".into(), "الله ينوّر، كمّل كده".into()),
        // Shown as cards, not with these words.
        Kind::Ayah => ("آية".into(), String::new()),
        Kind::Zikr => ("ذكر".into(), String::new()),
        Kind::Jumua => ("جهّز لصلاة الجمعة".into(), "غسل وتطيّب وبكّر للمسجد".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const DAY: Times = Times { fajr: 300, sunrise: 390, dhuhr: 720, asr: 900, maghrib: 1020, isha: 1100 };

    fn answer(fajr: &str) -> Value {
        json!({"data": {"timings": {"Fajr": fajr, "Sunrise": "06:30", "Dhuhr": "12:00", "Asr": "15:00", "Maghrib": "17:00", "Isha": "18:20"}}})
    }

    #[test]
    fn timings_are_read_with_or_without_a_zone() {
        assert_eq!(parse(&answer("05:00")), Some(DAY));
        assert_eq!(parse(&answer("05:00 (EET)")), Some(DAY));
    }

    #[test]
    fn a_broken_answer_is_refused() {
        assert_eq!(parse(&answer("soon")), None);
        assert_eq!(parse(&answer("25:00")), None);
        assert_eq!(parse(&json!({"data": "no such city"})), None);
    }

    #[test]
    fn each_prayer_gets_its_three_popups_and_azkar_twice() {
        let all = events(&DAY, false);
        assert_eq!(all.len(), 19);
        assert!(all.contains(&(410, Kind::Duha)));
        assert!(all.contains(&(1175, Kind::Sleep)));
        let friday = events(&DAY, true);
        assert_eq!(friday.len(), 21);
        assert!(friday.contains(&(390, Kind::Kahf)) && friday.contains(&(675, Kind::Jumua)));
        assert_eq!(all[..3], [(290, Kind::Before(Prayer::Fajr)), (300, Kind::Adhan(Prayer::Fajr)), (315, Kind::After(Prayer::Fajr))]);
        assert!(all.contains(&(395, Kind::Morning)));
        assert!(all.contains(&(935, Kind::Evening)));
        assert!(all.is_sorted_by_key(|(at, _)| *at));
    }

    #[test]
    fn he_knows_the_next_prayer() {
        assert_eq!(next(&DAY, 299), (Prayer::Fajr, 1));
        assert_eq!(next(&DAY, 720), (Prayer::Asr, 180));
        assert_eq!(next(&DAY, 1200), (Prayer::Fajr, 540), "tomorrow's");
        assert_eq!(wait_text(Prayer::Asr, 65), "باقي ١ ساعة و٥ دقيقة على أذان العصر");
        assert_eq!(wait_text(Prayer::Isha, 40), "باقي ٤٠ دقيقة على أذان العشاء");
    }

    #[test]
    fn what_is_over_ten_minutes_late_is_skipped() {
        let list = [(100, Kind::Morning), (105, Kind::Evening)];
        assert_eq!(due(&list, 99, 100), [Kind::Morning]);
        assert_eq!(due(&list, 100, 104), [], "said once");
        assert_eq!(due(&list, 0, 115), [Kind::Evening]);
        assert_eq!(due(&list, 0, 116), []);
    }
}
