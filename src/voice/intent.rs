//! What a heard sentence asks for. Pure, so it can be tested: the user's own
//! commands first, then the built-in ones.

use serde::{Deserialize, Serialize};

use super::act::ACTIONS;

/// One of the user's commands: say any of `say`, and everything in `run` is
/// opened (a program, a file, a folder, a link; `play:` before a sound file
/// plays it here).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Command {
    pub say: Vec<String>,
    pub run: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    Custom(usize),
    StopAdhan,
    /// The Azkar tab's section whose title has this word.
    Azkar(&'static str),
    NextPrayer,
    Time,
    /// `what` is empty when the sentence doesn't say.
    Remind { minutes: u32, what: String },
    /// Percent points up or down.
    Volume(i32),
    Mute(bool),
    Open(&'static str),
    /// One of `act::ACTIONS`.
    Do(&'static str),
    Unknown,
}

/// What can be said, for Settings. Only Arabic and English are understood, so
/// these are never translated.
pub const EXAMPLES_AR: [&[&str]; 6] = [
    &["وقّف الأذان", "الصلاة الجاية امتى؟"],
    &["أذكار الصباح", "أذكار المساء"],
    &["فكّرني بعد ربع ساعة", "الساعة كام؟"],
    &["علّي الصوت", "وطّي الصوت", "اكتم الصوت"],
    &["افتح المتصفح", "افتح يوتيوب", "افتح الحاسبة"],
    &["اقفل الشاشة", "سطح المكتب", "وقف الأغنية"],
];
pub const EXAMPLES_EN: [&[&str]; 6] = [
    &["Stop the adhan", "Next prayer"],
    &["Morning azkar", "Evening azkar"],
    &["Remind me in 10 minutes", "What time is it?"],
    &["Volume up", "Volume down", "Mute"],
    &["Open browser", "Open YouTube", "Open calculator"],
    &["Lock screen", "Show desktop", "Pause music"],
];

/// Without the marks and spellings that differ from one hearing to the next.
pub fn plain(s: &str) -> String {
    let letters: String = s
        .chars()
        .filter_map(|c| match c {
            '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}' => None,
            'أ' | 'إ' | 'آ' => Some('ا'),
            'ة' => Some('ه'),
            'ى' => Some('ي'),
            '٠'..='٩' => char::from_digit(c as u32 - '٠' as u32, 10),
            c if c.is_alphanumeric() => Some(c.to_ascii_lowercase()),
            _ => Some(' '),
        })
        .collect();
    letters.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn minutes(s: &str) -> Option<u32> {
    let has = |w: &str| s.contains(w);
    if has("ربع ساعه") {
        return Some(15);
    }
    if has("نص ساعه") || has("نصف ساعه") {
        return Some(30);
    }
    if has("دقيقتين") {
        return Some(2);
    }
    if has("ساعتين") {
        return Some(120);
    }
    if has("quarter of an hour") {
        return Some(15);
    }
    if has("half an hour") {
        return Some(30);
    }
    let words: Vec<&str> = s.split(' ').collect();
    // "ربعي ساعه", as it is sometimes written down.
    if has("ساع") && words.iter().any(|w| w.starts_with("ربع")) {
        return Some(15);
    }
    let unit = words.iter().position(|w| w.starts_with("دقيق") || w.starts_with("دقايق") || w.starts_with("دقائق") || w.starts_with("ساع") || w.starts_with("minute") || w.starts_with("hour"));
    let Some(at) = unit else { return None };
    let each = if words[at].starts_with("ساع") || words[at].starts_with("hour") { 60 } else { 1 };
    let before = at.checked_sub(1).map(|i| words[i]).unwrap_or("");
    let n = before.parse().ok().or(match before {
        "خمس" | "خمسه" => Some(5),
        "تلت" | "تلات" | "ثلاث" | "تلاته" => Some(3),
        "عشر" | "عشره" => Some(10),
        "عشرين" => Some(20),
        "تلاتين" | "ثلاثين" => Some(30),
        "اربعين" => Some(40),
        "خمسين" => Some(50),
        _ => None,
    });
    Some(n.unwrap_or(1) * each).filter(|m| (1..=24 * 60).contains(m))
}

/// How alike two sentences are, from 0 to 1, spaces aside.
fn alike(a: &str, b: &str) -> f32 {
    let a: Vec<char> = a.chars().filter(|c| *c != ' ').collect();
    let b: Vec<char> = b.chars().filter(|c| *c != ' ').collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let best = (corner + usize::from(x != y)).min(row[j] + 1).min(row[j + 1] + 1);
            corner = row[j + 1];
            row[j + 1] = best;
        }
    }
    1.0 - row[b.len()] as f32 / a.len().max(b.len()).max(1) as f32
}

/// The command whose words come closest, when close enough: for the small
/// slips of writing speech down.
fn closest(s: &str, custom: &[Command], least: f32) -> Option<Intent> {
    let own = custom.iter().enumerate().flat_map(|(i, c)| c.say.iter().map(move |p| (plain(p), Intent::Custom(i))));
    let built_in = [
        ("الصلاه الجايه امتي", Intent::NextPrayer),
        ("وقف الاذان", Intent::StopAdhan),
        ("اذكار الصباح", Intent::Azkar("الصباح")),
        ("اذكار المساء", Intent::Azkar("المساء")),
        ("علي الصوت", Intent::Volume(10)),
        ("وطي الصوت", Intent::Volume(-10)),
        ("الساعه كام", Intent::Time),
        ("افتح المتصفح", Intent::Open("https://www.google.com")),
    ];
    // Never guessed at: switching off and closing need the very words.
    let actions = ACTIONS.iter().filter(|a| !["shutdown", "restart", "sleep", "close"].contains(&a.id));
    own.chain(built_in.map(|(p, i)| (p.to_string(), i)))
        .chain(actions.flat_map(|a| a.say.iter().map(|p| (p.to_string(), Intent::Do(a.id)))))
        .map(|(p, i)| (alike(s, &p), i))
        .filter(|(score, _)| *score >= least)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, i)| i)
}

/// `least`: how alike a sentence must be to a command when no words match.
pub fn parse(heard: &str, custom: &[Command], least: f32) -> Intent {
    match exact(heard, custom) {
        Intent::Unknown => closest(&plain(heard), custom, least).unwrap_or(Intent::Unknown),
        found => found,
    }
}

fn exact(heard: &str, custom: &[Command]) -> Intent {
    let s = plain(heard);
    let has = |w: &str| s.contains(w);
    let any = |ws: &[&str]| ws.iter().any(|w| s.contains(w));
    if s.is_empty() {
        return Intent::Unknown;
    }
    // The longest phrase that was said wins.
    let own = custom
        .iter()
        .enumerate()
        .flat_map(|(i, c)| c.say.iter().map(move |p| (i, plain(p))))
        .filter(|(_, p)| !p.is_empty() && s.contains(p.as_str()))
        .max_by_key(|(_, p)| p.len());
    if let Some((i, _)) = own {
        return Intent::Custom(i);
    }
    let action = ACTIONS.iter().flat_map(|a| a.say.iter().map(move |p| (a.id, *p))).filter(|(_, p)| has(p)).max_by_key(|(_, p)| p.len());
    if let Some((id, _)) = action {
        return Intent::Do(id);
    }
    if any(&["فكرني", "ذكرني", "فكريني", "remind me"]) {
        if let Some(minutes) = minutes(&s) {
            let what = s.split_once(" ب").map_or("", |(_, w)| w);
            let what = if what.is_empty() || what.starts_with("عد ") { String::new() } else { what.to_string() };
            return Intent::Remind { minutes, what };
        }
    }
    let stop = any(&["وقف", "اسكت", "اقفل", "بطل", "stop"]);
    if stop && any(&["اذان", "ادان", "adhan", "azan"]) {
        return Intent::StopAdhan;
    }
    if any(&["azkar", "adhkar"]) {
        for (word, section) in [("morning", "الصباح"), ("evening", "المساء"), ("sleep", "النوم")] {
            if has(word) {
                return Intent::Azkar(section);
            }
        }
        return Intent::Azkar("");
    }
    if has("next prayer") {
        return Intent::NextPrayer;
    }
    if any(&["what time", "what s the time"]) {
        return Intent::Time;
    }
    if has("unmute") {
        return Intent::Mute(false);
    }
    if has("mute") {
        return Intent::Mute(true);
    }
    if has("volume up") {
        return Intent::Volume(10);
    }
    if has("volume down") {
        return Intent::Volume(-10);
    }
    if any(&["ذكر", "اذكار"]) {
        for (word, section) in [("صباح", "الصباح"), ("مساء", "المساء"), ("مسا", "المساء"), ("نوم", "النوم")] {
            if has(word) {
                return Intent::Azkar(section);
            }
        }
        return Intent::Azkar("");
    }
    if any(&["صلاه", "اذان", "ادان"]) && any(&["امتي", "الجايه", "القادمه", "كام", "فاضل", "باقي"]) {
        return Intent::NextPrayer;
    }
    if any(&["الساعه كام", "الوقت كام", "كام الساعه"]) {
        return Intent::Time;
    }
    if any(&["صوت", "الفوليوم"]) {
        if any(&["اكتم", "كتم", "اقفل"]) {
            return Intent::Mute(true);
        }
        if any(&["شغل", "افتح", "رجع"]) {
            return Intent::Mute(false);
        }
        if any(&["علي", "ارفع", "زود"]) {
            return Intent::Volume(10);
        }
        if any(&["وطي", "واطي", "قلل", "خفض", "نزل"]) {
            return Intent::Volume(-10);
        }
    }
    if any(&["افتح", "شغل", "open"]) {
        for (words, target) in [
            (&["المتصفح", "البراوزر", "جوجل", "النت", "browser"][..], "https://www.google.com"),
            (&["يوتيوب", "youtube"][..], "https://www.youtube.com"),
            (&["المفكره", "نوت باد", "notepad"][..], "notepad.exe"),
            (&["الحاسبه", "الاله الحاسبه", "calculator"][..], "calc.exe"),
            (&["الاعدادات", "settings"][..], "ms-settings:"),
        ] {
            if words.iter().any(|w| has(w)) {
                return Intent::Open(target);
            }
        }
    }
    Intent::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sentences_offered_are_understood() {
        let p = |s| parse(s, &[], 0.66);
        assert_eq!(p("وقّف الأذان"), Intent::StopAdhan);
        assert_eq!(p("اقرالي أذكار الصباح."), Intent::Azkar("الصباح"));
        assert_eq!(p("الصلاة الجاية امتى؟"), Intent::NextPrayer);
        assert_eq!(p("فكّرني بعد ربع ساعة"), Intent::Remind { minutes: 15, what: String::new() });
        assert_eq!(p("فكرني بعد ٥ دقايق"), Intent::Remind { minutes: 5, what: String::new() });
        assert_eq!(p("علّي الصوت"), Intent::Volume(10));
        assert_eq!(p("وطي الصوت"), Intent::Volume(-10));
        assert_eq!(p("افتح المتصفح"), Intent::Open("https://www.google.com"));
        assert_eq!(p("ازيك عامل ايه"), Intent::Unknown);
    }

    #[test]
    fn what_whisper_really_wrote_is_understood() {
        // Its base model, on an Arabic voice saying the sentences above.
        let p = |s| parse(s, &[], 0.66);
        assert_eq!(p("وقفل أذاني"), Intent::StopAdhan);
        assert_eq!(p("أذكروا صباحي"), Intent::Azkar("الصباح"));
        assert_eq!(p("أسلال الجيّة أمتي"), Intent::NextPrayer);
        assert_eq!(p("فكرني بعد ربعي ساعة"), Intent::Remind { minutes: 15, what: String::new() });
        assert_eq!(p("افتح المتصفحي"), Intent::Open("https://www.google.com"));
    }

    #[test]
    fn the_computer_is_controlled_by_its_words() {
        let p = |s| parse(s, &[], 0.55);
        assert_eq!(p("اقفل الشاشة"), Intent::Do("lock"));
        assert_eq!(p("اطفي الجهاز"), Intent::Do("shutdown"));
        assert_eq!(p("الغي الإطفاء"), Intent::Do("cancel"));
        assert_eq!(p("وقف الأغنية"), Intent::Do("play"));
        assert_eq!(p("وقف الأذان"), Intent::StopAdhan);
        // A near miss never switches the computer off.
        assert_ne!(p("اطفي الجها"), Intent::Do("shutdown"));
    }

    #[test]
    fn english_is_understood_too() {
        let p = |s| parse(s, &[], 0.66);
        assert_eq!(p("Stop the adhan."), Intent::StopAdhan);
        assert_eq!(p("Morning azkar"), Intent::Azkar("الصباح"));
        assert_eq!(p("Remind me in 10 minutes"), Intent::Remind { minutes: 10, what: String::new() });
        assert_eq!(p("Volume up"), Intent::Volume(10));
        assert_eq!(p("Open YouTube"), Intent::Open("https://www.youtube.com"));
        assert_eq!(p("Lock screen"), Intent::Do("lock"));
    }

    /// Settings lists them under "You can say".
    #[test]
    fn every_example_in_settings_is_understood() {
        for line in EXAMPLES_AR.iter().chain(&EXAMPLES_EN) {
            for said in *line {
                assert_ne!(parse(said, &[], 0.66), Intent::Unknown, "{said}");
            }
        }
    }

    #[test]
    fn the_users_own_commands_come_first() {
        let own = [
            Command { say: vec!["افتح شغلي".into()], run: vec![] },
            Command { say: vec!["افتح المتصفح".into()], run: vec![] },
        ];
        assert_eq!(parse("افتح شُغلي!", &own, 0.66), Intent::Custom(0));
        assert_eq!(parse("افتح المتصفح", &own, 0.66), Intent::Custom(1));
    }
}
