//! What a command can do to the computer besides opening things: `do:` one of
//! `ACTIONS`, `keys:` a shortcut, `type:` some text, `cmd:` a command line.

use std::os::windows::process::CommandExt;

use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput, VIRTUAL_KEY};

const NO_WINDOW: u32 = 0x0800_0000;

pub struct Action {
    pub id: &'static str,
    /// A key: shown with `tr`.
    pub label: &'static str,
    /// What says it without being taught, in `intent::plain` spelling.
    pub say: &'static [&'static str],
    /// What it does, in the same forms a command's `run` takes.
    does: &'static str,
}

const fn a(id: &'static str, label: &'static str, say: &'static [&'static str], does: &'static str) -> Action {
    Action { id, label, say, does }
}

pub const ACTIONS: &[Action] = &[
    a("lock", k!("Lock the screen"), &["اقفل الجهاز", "اقفل الشاشه", "قفل الشاشه", "lock screen", "lock the computer"], ""),
    a("sleep", k!("Sleep"), &["نيم الجهاز", "وضع السكون", "sleep mode"], "cmd:rundll32.exe powrprof.dll,SetSuspendState 0,1,0"),
    // Half a minute to change one's mind.
    a("shutdown", k!("Shut down"), &["اطفي الجهاز", "اطفي الكمبيوتر", "اقفل الكمبيوتر", "shut down the computer", "turn off the computer"], "cmd:shutdown /s /t 30"),
    a("restart", k!("Restart"), &["ريستارت", "اعد تشغيل الجهاز", "restart the computer"], "cmd:shutdown /r /t 30"),
    a("cancel", k!("Cancel shutdown"), &["الغي الاطفاء", "الغي الريستارت", "cancel shutdown", "cancel restart"], "cmd:shutdown /a"),
    a("desktop", k!("Show desktop"), &["سطح المكتب", "صغر كل حاجه", "show desktop", "minimize all"], "keys:win+d"),
    a("close", k!("Close window"), &["اقفل النافذه", "اقفل الشباك", "اقفل البرنامج", "close window"], "keys:alt+f4"),
    a("switch", k!("Previous window"), &["البرنامج اللي قبله", "بدل النافذه", "switch window"], "keys:alt+tab"),
    a("maximize", k!("Maximise window"), &["كبر النافذه", "maximize window"], "keys:win+up"),
    a("minimize", k!("Minimise window"), &["صغر النافذه", "minimize window"], "keys:win+down"),
    a("play", k!("Play or pause"), &["شغل الاغنيه", "وقف الاغنيه", "شغل الموسيقي", "وقف الموسيقي", "play music", "pause music", "stop music"], "keys:playpause"),
    a("next", k!("Next song"), &["الاغنيه الجايه", "اللي بعده", "next song"], "keys:nexttrack"),
    a("prev", k!("Previous song"), &["الاغنيه اللي فاتت", "اللي قبلها", "previous song"], "keys:prevtrack"),
    a("shot", k!("Screenshot"), &["سكرين شوت", "صور الشاشه", "لقطه شاشه", "screenshot", "screen shot"], "keys:win+shift+s"),
    a("taskman", k!("Task Manager"), &["مدير المهام", "task manager"], "keys:ctrl+shift+esc"),
    a("files", k!("Files"), &["افتح الملفات", "open files"], "keys:win+e"),
    a("copy", k!("Copy"), &["انسخ", "copy that"], "keys:ctrl+c"),
    a("paste", k!("Paste"), &["الزق", "paste it"], "keys:ctrl+v"),
    a("undo", k!("Undo"), &["تراجع", "undo that"], "keys:ctrl+z"),
    a("save", k!("Save"), &["احفظ الملف", "save file"], "keys:ctrl+s"),
    a("enter", k!("Press Enter"), &["دوس انتر", "press enter"], "keys:enter"),
];

pub fn action(id: &str) -> Option<&'static Action> {
    ACTIONS.iter().find(|a| a.id == id)
}

/// The keys of `"ctrl+shift+esc"`, in the order they go down.
pub fn keys(s: &str) -> Option<Vec<u16>> {
    s.split('+')
        .map(|name| {
            let name = name.trim().to_ascii_lowercase();
            Some(match name.as_str() {
                "ctrl" => 0x11,
                "shift" => 0x10,
                "alt" => 0x12,
                "win" => 0x5B,
                "enter" => 0x0D,
                "esc" => 0x1B,
                "tab" => 0x09,
                "space" => 0x20,
                "backspace" => 0x08,
                "delete" => 0x2E,
                "home" => 0x24,
                "end" => 0x23,
                "pageup" => 0x21,
                "pagedown" => 0x22,
                "left" => 0x25,
                "up" => 0x26,
                "right" => 0x27,
                "down" => 0x28,
                "playpause" => 0xB3,
                "nexttrack" => 0xB0,
                "prevtrack" => 0xB1,
                n => {
                    if let Some(f) = n.strip_prefix('f').and_then(|f| f.parse::<u16>().ok()) {
                        (1..=24).contains(&f).then(|| 0x6F + f)?
                    } else {
                        let b = n.as_bytes();
                        (b.len() == 1 && b[0].is_ascii_alphanumeric()).then(|| u16::from(b[0].to_ascii_uppercase()))?
                    }
                }
            })
        })
        .collect()
}

fn key(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn send(input: &[INPUT]) {
    unsafe {
        SendInput(input, size_of::<INPUT>() as i32);
    }
}

/// Does `target` when it is one of the forms above; false for something to
/// open.
pub fn run(target: &str) -> bool {
    if let Some(id) = target.strip_prefix("do:") {
        match action(id) {
            Some(a) if a.id == "lock" => unsafe {
                let _ = LockWorkStation();
            },
            Some(a) => {
                run(a.does);
            }
            None => {}
        }
    } else if let Some(shortcut) = target.strip_prefix("keys:") {
        if let Some(keys) = keys(shortcut) {
            let down = keys.iter().map(|&k| key(k, 0, KEYBD_EVENT_FLAGS(0)));
            let up = keys.iter().rev().map(|&k| key(k, 0, KEYEVENTF_KEYUP));
            send(&down.chain(up).collect::<Vec<_>>());
        }
    } else if let Some(text) = target.strip_prefix("type:") {
        let input: Vec<INPUT> = text.encode_utf16().flat_map(|c| [key(0, c, KEYEVENTF_UNICODE), key(0, c, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]).collect();
        send(&input);
    } else if let Some(line) = target.strip_prefix("cmd:") {
        let _ = std::process::Command::new("cmd").arg("/c").raw_arg(line).creation_flags(NO_WINDOW).spawn();
    } else {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_are_read_and_nonsense_is_not() {
        assert_eq!(keys("ctrl+shift+esc"), Some(vec![0x11, 0x10, 0x1B]));
        assert_eq!(keys("win+d"), Some(vec![0x5B, 0x44]));
        assert_eq!(keys("f5"), Some(vec![0x74]));
        assert_eq!(keys("ctrl+banana"), None);
    }

    #[test]
    fn every_action_does_something_it_can_read() {
        for a in ACTIONS {
            assert!(a.id == "lock" || a.does.starts_with("cmd:") || a.does.strip_prefix("keys:").and_then(keys).is_some(), "{}", a.id);
            assert!(a.say.iter().all(|s| crate::voice::intent::plain(s) == *s), "{}", a.id);
        }
    }
}
