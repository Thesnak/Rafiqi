//! The Azkar tab's words: azkar, and the verses read with them. The verses
//! are the Hafs text from api.quran.com, for the mushaf font, kept in
//! `res/quran/verses.json`.

pub mod card;
pub mod panel;

use serde::Deserialize;

#[derive(Deserialize)]
struct Ayah {
    n: u16,
    text: String,
}

#[derive(Deserialize)]
struct Surah {
    title: String,
    #[serde(default)]
    basmala: String,
    ayahs: Vec<Ayah>,
}

/// One thing to read, `times` over.
#[derive(Clone)]
pub struct Zikr {
    /// What it is called, over its words.
    pub title: String,
    pub text: String,
    pub times: u16,
    /// Written in the mushaf's script.
    pub quran: bool,
}

pub struct Section {
    pub title: String,
    pub items: Vec<Zikr>,
}

pub fn arabic_digits(n: u16) -> String {
    n.to_string().chars().map(|c| char::from_u32(0x0660 + c as u32 - '0' as u32).unwrap_or(c)).collect()
}

/// A passage as one piece; the mushaf font draws each verse's number as its
/// ornament. A surah's Basmala goes on a line of its own.
fn passage(s: &Surah) -> String {
    let all = s.ayahs.iter().map(|a| a.text.as_str()).collect::<Vec<_>>().join(" ");
    if s.basmala.is_empty() { all } else { format!("{}\n{all}", s.basmala) }
}

pub fn sections() -> Vec<Section> {
    let quran: Vec<Surah> = serde_json::from_str(include_str!("../../res/quran/verses.json")).unwrap_or_default();
    // In the file's order: Al-Kursi, the end of Al-Baqara, the three Quls, Al-Mulk.
    let read = |i: usize, times| quran.get(i).map(|s| Zikr { title: s.title.clone(), text: passage(s), times, quran: true });
    let say = |title: &str, text: &str, times| Some(Zikr { title: title.into(), text: text.into(), times, quran: false });
    let quls = |times| (2..5).filter_map(move |i| read(i, times));
    let day = |morning: bool| {
        let (dawn, this) = if morning { ("أصبحنا وأصبح", "هذا اليوم") } else { ("أمسينا وأمسى", "هذه الليلة") };
        let mut items: Vec<Zikr> = read(0, 1).into_iter().chain(quls(3)).collect();
        items.extend(
            [
                say("الملك لله", &format!("{dawn} الملك لله، والحمد لله، لا إله إلا الله وحده لا شريك له، له الملك وله الحمد وهو على كل شيء قدير. ربِّ أسألك خير ما في {this} وخير ما بعده، وأعوذ بك من شر ما في {this} وشر ما بعده."), 1),
                say("سيد الاستغفار", "اللهم أنت ربي لا إله إلا أنت، خلقتني وأنا عبدك، وأنا على عهدك ووعدك ما استطعت، أعوذ بك من شر ما صنعت، أبوء لك بنعمتك عليّ، وأبوء بذنبي فاغفر لي، فإنه لا يغفر الذنوب إلا أنت.", 1),
                say("الرضا", "رضيت بالله ربًا، وبالإسلام دينًا، وبمحمد ﷺ نبيًا.", 3),
                say("التحصين", "بسم الله الذي لا يضر مع اسمه شيء في الأرض ولا في السماء وهو السميع العليم.", 3),
                say("الاستغاثة", "يا حي يا قيوم برحمتك أستغيث، أصلح لي شأني كله، ولا تكلني إلى نفسي طرفة عين.", 1),
                say("التسبيح", "سبحان الله وبحمده.", 100),
            ]
            .into_iter()
            .flatten(),
        );
        items
    };
    let sleep: Vec<Zikr> = read(0, 1)
        .into_iter()
        .chain(read(1, 1))
        .chain(quls(3))
        .chain([say("دعاء النوم", "باسمك اللهم أموت وأحيا.", 1), say("التسبيح", "سبحان الله.", 33), say("التحميد", "الحمد لله.", 33), say("التكبير", "الله أكبر.", 34)].into_iter().flatten())
        .collect();
    let mut out = vec![
        Section { title: "أذكار الصباح".into(), items: day(true) },
        Section { title: "أذكار المساء".into(), items: day(false) },
        Section { title: "قبل النوم".into(), items: sleep },
    ];
    out.extend(quran.iter().map(|s| Section { title: s.title.clone(), items: vec![Zikr { title: s.title.clone(), text: passage(s), times: 1, quran: true }] }));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_section_has_something_to_read() {
        let all = sections();
        assert_eq!(all.len(), 9);
        assert!(all.iter().all(|s| !s.items.is_empty() && s.items.iter().all(|z| !z.text.is_empty() && z.times > 0)));
        assert_eq!(all[8].title, "سورة الملك");
        assert!(all[8].items[0].text.ends_with("٣٠"));
        assert!(all[8].items[0].text.contains('\n'));
    }
}
