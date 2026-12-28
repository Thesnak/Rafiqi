//! Spoken commands: a key starts listening, Whisper on this PC writes down
//! what was said, and `intent` says what it asks for. The user's own
//! commands are in `data\voice.json`.

pub mod act;
pub mod engine;
mod find;
pub mod intent;
mod record;

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

pub use intent::{Command, Intent, parse};

use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::MB_OK;

use crate::config::{VoiceCfg, data_dir};
use crate::events::{AppEvent, EventSender};
use crate::i18n::{tr, trf};
use crate::{kept, log};

#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// The microphone is done; Whisper is working.
    Thinking,
    Heard(String),
    /// No command knew it, but something has that name.
    Found(String, PathBuf),
    /// Why not, to be shown.
    Failed(&'static str),
}

pub fn commands_file() -> PathBuf {
    data_dir().join("voice.json")
}

pub fn commands() -> Vec<Command> {
    kept::load(&commands_file())
}

static BUSY: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);

/// How alike a sentence must be for the setting's strictness.
pub fn least(strictness: &str) -> f32 {
    match strictness {
        "strict" => 0.85,
        "loose" => 0.55,
        _ => 0.66,
    }
}

fn beep(cfg: &VoiceCfg) {
    if cfg.beep {
        unsafe {
            let _ = MessageBeep(MB_OK);
        }
    }
}

/// One sentence from the microphone, written down.
fn hear(cfg: &VoiceCfg, thinking: impl FnOnce()) -> Result<String, &'static str> {
    beep(cfg);
    let mut limits = record::Limits::new(cfg.sensitivity, cfg.silence_ms, cfg.seconds);
    // Only the user ends it, or the longest time.
    if cfg.mode != "auto" {
        limits.quiet = usize::MAX;
    }
    let mut samples = record::record(&STOP, limits).ok_or_else(|| tr("No microphone is working"))?;
    record::louder(&mut samples);
    beep(cfg);
    thinking();
    let wav = engine::dir().join("heard.wav");
    record::write_wav(&wav, &samples).map_err(|_| tr("The recording couldn't be saved"))?;
    let text = engine::transcribe(&cfg.model, &cfg.language, cfg.quality == "accurate", &wav);
    let _ = std::fs::remove_file(&wav);
    text.ok_or_else(|| tr("Whisper didn't start"))
}

/// Watches the voice key while it is held down, and only then.
fn stop_on_release(cfg: &VoiceCfg) {
    let Some(vk) = cfg.key.vk() else { return };
    crate::net::spawn("voice-key", move || {
        while unsafe { GetAsyncKeyState(i32::from(vk)) } < 0 {
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        STOP.store(true, Ordering::Relaxed);
    });
}

/// The key: starts listening, or ends it when already listening. True when
/// it started.
pub fn press(cfg: &VoiceCfg, tx: &EventSender) -> bool {
    if BUSY.swap(true, Ordering::Relaxed) {
        STOP.store(true, Ordering::Relaxed);
        return false;
    }
    STOP.store(false, Ordering::Relaxed);
    if cfg.mode == "hold" {
        stop_on_release(cfg);
    }
    let (cfg, tx) = (cfg.clone(), tx.clone());
    crate::net::spawn("listen", move || {
        let news = match hear(&cfg, || tx.send(AppEvent::Voice(News::Thinking))) {
            Ok(text) => match find::wanted(&text).filter(|_| parse(&text, &commands(), least(&cfg.strictness)) == Intent::Unknown) {
                Some(words) => find::find(&words).map_or_else(|| News::Heard(text.clone()), |path| News::Found(text.clone(), path)),
                None => News::Heard(text),
            },
            Err(why) => News::Failed(why),
        };
        BUSY.store(false, Ordering::Relaxed);
        tx.send(AppEvent::Voice(news));
    });
    true
}

/// What Settings says while it listens for itself.
static SAID: Mutex<String> = Mutex::new(String::new());

pub fn said() -> String {
    SAID.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn say(words: impl Into<String>) {
    *SAID.lock().unwrap_or_else(|e| e.into_inner()) = words.into();
}

/// Whether the microphone or Whisper is at work.
pub fn busy() -> bool {
    BUSY.load(Ordering::Relaxed)
}

/// Listens for Settings and gives `with` what was heard.
fn listen_here(cfg: &VoiceCfg, with: impl FnOnce(String) + Send + 'static) {
    if BUSY.swap(true, Ordering::Relaxed) {
        STOP.store(true, Ordering::Relaxed);
        return;
    }
    STOP.store(false, Ordering::Relaxed);
    say(tr("Listening… Say the sentence"));
    let cfg = cfg.clone();
    crate::net::spawn("listen-here", move || {
        match hear(&cfg, || say(tr("Writing down what you said…"))) {
            Ok(text) if !intent::plain(&text).is_empty() => with(text),
            Ok(_) => say(tr("Nothing was heard. Try again.")),
            Err(why) => say(why),
        }
        BUSY.store(false, Ordering::Relaxed);
    });
}

/// What an intent will do, in words.
fn meaning(i: &Intent) -> &'static str {
    match i {
        Intent::Custom(_) => tr("One of your commands"),
        Intent::StopAdhan => tr("Stop the adhan"),
        Intent::Azkar(_) => tr("Open the azkar"),
        Intent::NextPrayer => tr("Next prayer"),
        Intent::Time => tr("The time"),
        Intent::Remind { .. } => tr("Reminder"),
        Intent::Volume(_) | Intent::Mute(_) => tr("Volume"),
        Intent::Open(_) => tr("Open an app"),
        Intent::Do(id) => act::action(id).map_or("", |a| tr(a.label)),
        Intent::Unknown => tr("Not a known command"),
    }
}

/// The microphone test: says what was heard and understood, does nothing.
pub fn try_it(cfg: &VoiceCfg) {
    let least = least(&cfg.strictness);
    listen_here(cfg, move |text| {
        let meant = meaning(&parse(&text, &commands(), least));
        say(trf("Heard “{}”: {}", &[&text.trim_end_matches('.'), &meant]));
    });
}

/// Where the next sentence taught goes.
#[derive(Clone, Debug)]
pub enum Teach {
    /// A new command that does this.
    New(String),
    /// In place of phrase `1` of command `0`.
    Phrase(usize, usize),
    /// Another way of saying command `0`.
    Also(usize),
}

fn taught(all: &mut Vec<Command>, teach: Teach, phrase: String) {
    match teach {
        Teach::New(target) => all.push(Command { say: vec![phrase], run: vec![target] }),
        Teach::Phrase(i, p) => set_phrase(all, i, p, phrase),
        Teach::Also(i) => {
            if let Some(c) = all.get_mut(i).filter(|c| !c.say.contains(&phrase)) {
                c.say.push(phrase);
            }
        }
    }
}

fn set_phrase(all: &mut [Command], i: usize, p: usize, phrase: String) {
    if let Some(old) = all.get_mut(i).and_then(|c| c.say.get_mut(p)).filter(|_| !phrase.is_empty()) {
        *old = phrase;
    }
}

/// A command always keeps one phrase, or nothing could say it.
fn drop_phrase(all: &mut [Command], i: usize, p: usize) {
    if let Some(c) = all.get_mut(i).filter(|c| c.say.len() > 1 && p < c.say.len()) {
        c.say.remove(p);
    }
}

fn change(with: impl FnOnce(&mut Vec<Command>)) {
    let mut all = commands();
    with(&mut all);
    if let Err(e) = keep(&all) {
        log::debug(&format!("changing the commands failed: {e}"));
    }
}

/// A phrase typed over in Settings.
pub fn rewrite(i: usize, p: usize, typed: &str) {
    change(|all| set_phrase(all, i, p, intent::plain(typed)));
}

pub fn forget_phrase(i: usize, p: usize) {
    change(|all| drop_phrase(all, i, p));
}

/// Listens for the words of a command and keeps them.
pub fn learn(cfg: &VoiceCfg, teach: Teach) {
    // Settings has no key to hold.
    let cfg = VoiceCfg { mode: if cfg.mode == "auto" { "auto".into() } else { "manual".into() }, ..cfg.clone() };
    listen_here(&cfg, move |text| {
        let phrase = intent::plain(&text);
        let mut all = commands();
        taught(&mut all, teach, phrase.clone());
        match keep(&all) {
            Ok(()) => say(trf("Saved: “{}”", &[&phrase])),
            Err(e) => {
                log::debug(&format!("keeping the command failed: {e}"));
                say(tr("The command couldn't be saved"));
            }
        }
    });
}

/// Laid out to be edited by hand.
fn keep(all: &[Command]) -> std::io::Result<()> {
    std::fs::write(commands_file(), serde_json::to_vec_pretty(all).unwrap_or_default())
}

pub fn remove(i: usize) {
    let mut all = commands();
    if i < all.len() {
        all.remove(i);
        if let Err(e) = keep(&all) {
            log::debug(&format!("removing the command failed: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_replaced_or_added_to_the_right_command() {
        let mut all = vec![];
        taught(&mut all, Teach::New("do:lock".into()), "اقفل".into());
        taught(&mut all, Teach::Also(0), "قفل".into());
        taught(&mut all, Teach::Also(0), "قفل".into());
        assert_eq!(all[0].say, ["اقفل", "قفل"]);
        taught(&mut all, Teach::Phrase(0, 1), "تاني".into());
        assert_eq!(all[0].say, ["اقفل", "تاني"]);
        taught(&mut all, Teach::Phrase(7, 0), "مفيش".into());
        drop_phrase(&mut all, 0, 0);
        drop_phrase(&mut all, 0, 0);
        assert_eq!(all[0].say, ["تاني"]);
        assert_eq!(all.len(), 1);
    }
}
