//! "افتح كورس data engineering": when no command knows the words, a file,
//! folder or shortcut with such a name is looked for in the usual places.

use std::path::{Path, PathBuf};

use super::intent::plain;

/// Folders deep, and files looked at, before giving up.
const DEPTH: usize = 4;
const MOST: usize = 40_000;

/// Words that say what kind of thing, not which one.
const FILLER: [&str; 14] = ["ال", "كورس", "الكورس", "course", "فولدر", "الفولدر", "folder", "ملف", "الملف", "برنامج", "بتاع", "بتاعت", "the", "لي"];

/// The words of the name asked for, when the sentence asks to open one.
pub fn wanted(heard: &str) -> Option<Vec<String>> {
    let s = plain(heard);
    let mut words = s.split(' ');
    let verb = words.next()?;
    if !["افتح", "افتحلي", "شغل", "شغلي", "شغللي", "open"].contains(&verb) {
        return None;
    }
    let names: Vec<String> = words
        .filter(|w| !FILLER.contains(w))
        // "الdata", as the article and an English word are often written.
        .map(|w| w.strip_prefix("ال").filter(|rest| rest.is_ascii()).unwrap_or(w).to_string())
        .filter(|w| !w.is_empty())
        .collect();
    names.iter().any(|w| w.chars().count() >= 3).then_some(names)
}

/// Lower is better; `None` when a word is missing from the name.
fn score(name: &str, words: &[String]) -> Option<usize> {
    let name = plain(name);
    words.iter().all(|w| name.contains(w.as_str())).then(|| name.len())
}

fn walk(dir: &Path, depth: usize, seen: &mut usize, words: &[String], best: &mut Option<(usize, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        *seen += 1;
        if *seen > MOST {
            return;
        }
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || ["node_modules", "target", "AppData"].contains(&name.as_str()) {
            continue;
        }
        let stem = if kind.is_dir() { name.clone() } else { path.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned()) };
        if let Some(n) = score(&stem, words) {
            if best.as_ref().is_none_or(|(least, _)| n < *least) {
                *best = Some((n, path.clone()));
            }
        }
        if kind.is_dir() && depth < DEPTH {
            walk(&path, depth + 1, seen, words, best);
        }
    }
}

/// The closest name in the Start menu, the user's folders and other drives.
pub fn find(words: &[String]) -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let mut places = Vec::new();
    for (root, tail) in [("APPDATA", r"Microsoft\Windows\Start Menu"), ("ProgramData", r"Microsoft\Windows\Start Menu"), ("USERPROFILE", "Desktop"), ("USERPROFILE", "Documents"), ("USERPROFILE", "Downloads"), ("USERPROFILE", "Videos")] {
        places.extend(var(root).map(|r| r.join(tail)));
    }
    places.extend((b'D'..=b'H').map(|d| PathBuf::from(format!("{}:\\", char::from(d)))));
    let (mut seen, mut best) = (0, None);
    for place in places {
        walk(&place, 1, &mut seen, words, &mut best);
    }
    best.map(|(_, path)| path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_is_taken_from_a_mixed_sentence() {
        assert_eq!(wanted("افتح كورس ال data engineering."), Some(vec!["data".into(), "engineering".into()]));
        assert_eq!(wanted("افتحلي الData Engineering"), Some(vec!["data".into(), "engineering".into()]));
        assert_eq!(wanted("ازيك عامل ايه"), None);
    }

    #[test]
    fn every_word_must_be_in_the_name_and_the_shortest_wins() {
        let words = wanted("افتح data engineering").unwrap();
        assert!(score("Data_Engineering", &words) < score("Data Engineering notes", &words));
        assert_eq!(score("Data science", &words), None);
    }
}
