//! The Arabic of reminders ("كلم ماما ٦ المغرب"), Egyptian and standard.
//! Words are matched in a plain spelling (`plain`); what is left of the text
//! keeps the spelling it was typed in.

use super::{Clock, DAY_MIN, MOST_IN, Words, hour_minute};

/// A word as it is matched: no vowel marks, one alef, a final ه for ة and
/// ordinary digits. Anything that isn't Arabic comes back unchanged.
pub(super) fn plain(word: &str) -> String {
    word.trim_end_matches(['،', '؛', '؟'])
        .chars()
        .filter(|c| !matches!(c, '\u{064B}'..='\u{0652}' | '\u{0640}'))
        .map(|c| match c {
            'أ' | 'إ' | 'آ' => 'ا',
            'ة' => 'ه',
            '٠'..='٩' => char::from(b'0' + (u32::from(c) - u32::from('٠')) as u8),
            c => c,
        })
        .collect()
}

/// The English word the rest of the reading knows, for a day.
pub(super) fn day_word(plain: &str) -> Option<&'static str> {
    Some(match plain {
        "النهارده" | "اليوم" => "today",
        "الليله" => "tonight",
        "بكره" | "غدا" => "tomorrow",
        "الاثنين" | "الاتنين" => "monday",
        "الثلاثاء" | "التلات" => "tuesday",
        "الاربعاء" | "الاربع" => "wednesday",
        "الخميس" => "thursday",
        "الجمعه" | "جمعه" => "friday",
        "السبت" => "saturday",
        "الاحد" | "الحد" => "sunday",
        "يناير" => "january",
        "فبراير" => "february",
        "مارس" => "march",
        "ابريل" => "april",
        "مايو" => "may",
        "يونيو" | "يونيه" => "june",
        "يوليو" | "يوليه" => "july",
        "اغسطس" => "august",
        "سبتمبر" => "september",
        "اكتوبر" => "october",
        "نوفمبر" => "november",
        "ديسمبر" => "december",
        _ => return None,
    })
}

/// How a part of the day turns a 12-hour number into a 24-hour one.
#[derive(Clone, Copy)]
enum Part {
    Morning,
    Noon,
    Afternoon,
    Night,
}

fn part(s: &str) -> Option<Part> {
    Some(match s {
        "الصبح" | "صباحا" | "الفجر" | "الصباح" => Part::Morning,
        "الظهر" | "ظهرا" => Part::Noon,
        "العصر" | "المغرب" | "مساء" | "المساء" | "المسا" => Part::Afternoon,
        "بالليل" | "ليلا" | "العشا" | "العشاء" => Part::Night,
        _ => return None,
    })
}

fn hour_word(s: &str) -> Option<u32> {
    const HOURS: [&[&str]; 12] = [
        &["واحده"],
        &["اتنين", "الثانيه", "تانيه"],
        &["تلاته", "الثالثه"],
        &["اربعه", "الرابعه"],
        &["خمسه", "الخامسه"],
        &["سته", "السادسه"],
        &["سبعه", "السابعه"],
        &["تمانيه", "الثامنه"],
        &["تسعه", "التاسعه"],
        &["عشره", "العاشره"],
        &["حداشر"],
        &["اتناشر"],
    ];
    HOURS.iter().position(|names| names.contains(&s)).map(|i| i as u32 + 1)
}

/// Minutes added by "ونص", "وربع" or "الا ربع" at `i`, and the words taken.
fn fraction(w: &Words, i: usize) -> (i64, usize) {
    match (w.at(i), w.at(i + 1)) {
        ("ونص" | "ونصف", _) => (30, 1),
        ("وربع", _) => (15, 1),
        ("وتلت" | "وثلث", _) => (20, 1),
        ("الا", "ربع") => (-15, 2),
        ("الا", "تلت" | "ثلث") => (-20, 2),
        _ => (0, 0),
    }
}

/// "الساعه 6 ونص", "6 المغرب"; a number alone is no time.
pub(super) fn find_clock(w: &mut Words) -> Option<(usize, Clock)> {
    for i in (0..w.low.len()).rev() {
        if w.used[i] {
            continue;
        }
        let led = w.before(i) == "الساعه";
        let number = hour_minute(w.at(i)).or_else(|| if led { hour_word(w.at(i)).map(|h| (h, 0)) } else { None });
        let Some((h, m)) = number.filter(|(h, _)| *h < 24) else { continue };
        let (add, more) = fraction(w, i + 1);
        let part = part(w.at(i + 1 + more));
        if !led && part.is_none() {
            continue;
        }
        let twelve = h % 12;
        let hour = match part {
            None => h,
            Some(_) if h > 12 => h,
            Some(Part::Morning) => twelve,
            // "1 الظهر" is 13:00, "11 الظهر" is before noon.
            Some(Part::Noon) if h == 11 => 11,
            Some(Part::Noon | Part::Afternoon) => twelve + 12,
            // The small hours are still "night"; 12 is midnight.
            Some(Part::Night) if h == 12 => 24,
            Some(Part::Night) if h < 5 => h,
            Some(Part::Night) => twelve + 12,
        };
        let minute = (i64::from(hour * 60 + m) + add).rem_euclid(DAY_MIN + 1);
        let either = part.is_none() && (1..12).contains(&h);
        let start = if led { i - 1 } else { i };
        let end = i + 1 + more + usize::from(part.is_some());
        w.take(start, end - start);
        return Some((start, Clock { minute, either }));
    }
    None
}

/// "بعد ربع ساعه", "بعد 3 ايام", "بعد ساعتين": minutes from now.
pub(super) fn find_in(w: &mut Words) -> Option<i64> {
    for i in 0..w.low.len() {
        if w.at(i) != "بعد" {
            continue;
        }
        let (first, second) = (w.at(i + 1), w.at(i + 2));
        let found = match first {
            "دقيقتين" => Some((2, 2)),
            "ساعتين" => Some((120, 2)),
            "يومين" => Some((2 * DAY_MIN, 2)),
            "اسبوعين" => Some((14 * DAY_MIN, 2)),
            "نص" | "نصف" if second == "ساعه" => Some((30, 3)),
            "ربع" if second == "ساعه" => Some((15, 3)),
            "تلت" | "ثلث" if second == "ساعه" => Some((20, 3)),
            _ => match first.parse::<i64>() {
                Ok(n) if (1..=MOST_IN).contains(&n) => unit(second).map(|each| (n * each, 3)),
                Ok(_) => None,
                Err(_) => unit(first).map(|each| (each, 2)),
            },
        };
        if let Some((minutes, words)) = found {
            w.take(i, words);
            return Some(minutes);
        }
    }
    None
}

fn unit(s: &str) -> Option<i64> {
    Some(match s {
        "دقيقه" | "دقايق" | "دقائق" => 1,
        "ساعه" | "ساعات" => 60,
        "يوم" | "ايام" => DAY_MIN,
        "اسبوع" | "اسابيع" => 7 * DAY_MIN,
        _ => return None,
    })
}
