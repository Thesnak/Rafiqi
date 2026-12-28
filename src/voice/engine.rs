//! Whisper on this PC (whisper.cpp): fetched only when asked for in
//! Settings, checked against its SHA-256, and run for one sentence at a time.
//! Nothing heard leaves the PC.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::config::data_dir;
use crate::kept;
use crate::net::Net;

const ENGINE_URL: &str = "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip";
const ENGINE_SHA: &str = "ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b";
const NO_WINDOW: u32 = 0x0800_0000;

/// A model's name in config.toml, its file, its SHA-256 and its size in MB.
pub const MODELS: [(&str, &str, &str, u32); 2] = [
    ("base", "ggml-base.bin", "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe", 148),
    ("small", "ggml-small.bin", "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b", 488),
];

pub fn dir() -> PathBuf {
    data_dir().join("voice")
}

/// `name` is "base", "small" or the path of a model the user chose.
fn model_file(name: &str) -> PathBuf {
    match MODELS.iter().find(|m| m.0 == name) {
        Some((_, file, ..)) => dir().join(file),
        None => PathBuf::from(name),
    }
}

/// The models the user added from elsewhere on this PC.
fn added_file() -> PathBuf {
    dir().join("models.json")
}

/// Adds a model file of the user's to the list, when it looks like one.
pub fn add(path: &str) -> bool {
    let file = Path::new(path);
    if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("bin")) || !file.is_file() {
        return false;
    }
    let mut all: Vec<String> = kept::load(&added_file());
    if !all.iter().any(|p| p == path) {
        all.push(path.to_string());
    }
    let _ = std::fs::create_dir_all(dir());
    kept::save(&added_file(), &all).is_ok()
}

/// Every model that can be used now: its config name and what to call it.
pub fn models() -> Vec<(String, String)> {
    let ours = MODELS.iter().filter(|m| has_model(m.0)).map(|m| (m.0.to_string(), format!("{} · {} MB", m.0, m.3)));
    let added: Vec<String> = kept::load(&added_file());
    let theirs = added.into_iter().filter(|p| Path::new(p).is_file()).map(|p| {
        let label = Path::new(&p).file_name().map_or_else(|| p.clone(), |n| n.to_string_lossy().into_owned());
        (p, label)
    });
    ours.chain(theirs).collect()
}

/// Ours are deleted; a file of the user's only leaves the list.
pub fn delete(model: &str) {
    if MODELS.iter().any(|m| m.0 == model) {
        let _ = std::fs::remove_file(model_file(model));
    } else {
        let mut all: Vec<String> = kept::load(&added_file());
        all.retain(|p| p != model);
        let _ = kept::save(&added_file(), &all);
    }
}

/// `name` under `at`, however deep the archive put it.
fn find(at: &Path, name: &str) -> Option<PathBuf> {
    for entry in std::fs::read_dir(at).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find(&path, name) {
                return Some(found);
            }
        } else if entry.file_name() == name {
            return Some(path);
        }
    }
    None
}

fn program() -> Option<PathBuf> {
    find(&dir().join("bin"), "whisper-cli.exe")
}

pub fn has_model(name: &str) -> bool {
    model_file(name).is_file()
}

pub fn ready(model: &str) -> bool {
    has_model(model) && program().is_some()
}

/// Percent of the download going on; `IDLE` when none, `FAILED` after one
/// that didn't work.
static PROGRESS: AtomicU32 = AtomicU32::new(IDLE);
pub const IDLE: u32 = 1000;
pub const FAILED: u32 = 1001;

pub fn progress() -> u32 {
    PROGRESS.load(Ordering::Relaxed)
}

fn fetch(model: &str) -> Option<()> {
    let net = Net::new().ok()?;
    std::fs::create_dir_all(dir().join("bin")).ok()?;
    if program().is_none() {
        let zip = dir().join("engine.zip");
        net.download(ENGINE_URL, &zip, ENGINE_SHA, |_| {}).ok()?;
        // Windows' own tar opens zip files.
        let tar = PathBuf::from(std::env::var_os("SystemRoot")?).join(r"System32\tar.exe");
        let unpacked = std::process::Command::new(tar).arg("-xf").arg(&zip).arg("-C").arg(dir().join("bin")).creation_flags(NO_WINDOW).status().ok()?;
        let _ = std::fs::remove_file(&zip);
        unpacked.success().then_some(())?;
    }
    if !has_model(model) {
        let Some((_, file, sha, mb)) = MODELS.iter().find(|m| m.0 == model) else { return Some(()) };
        let url = format!("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/{file}");
        let total = u64::from(*mb) * 1_000_000;
        net.download(&url, &model_file(model), sha, |got| PROGRESS.store((got * 100 / total).min(99) as u32, Ordering::Relaxed)).ok()?;
    }
    Some(())
}

/// Gets what is missing for `model`, on a thread of its own.
pub fn download(model: String) {
    if progress() < IDLE {
        return;
    }
    PROGRESS.store(0, Ordering::Relaxed);
    crate::net::spawn("whisper-download", move || {
        let done = fetch(&model).is_some();
        PROGRESS.store(if done { IDLE } else { FAILED }, Ordering::Relaxed);
    });
}

/// What was said in `wav`, in `language` ("ar", "en" or "auto").
pub fn transcribe(model: &str, language: &str, accurate: bool, wav: &Path) -> Option<String> {
    let exe = program()?;
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    // Fast hears half of Whisper's half-minute and tries once: several times
    // quicker. Accurate hears it all and weighs five readings.
    let how: &[&str] = if accurate { &["-bs", "5", "-bo", "5"] } else { &["-ac", "768", "-bs", "1", "-bo", "1", "-nf"] };
    let out = std::process::Command::new(&exe)
        .current_dir(exe.parent()?)
        .arg("-m")
        .arg(model_file(model))
        .arg("-f")
        .arg(wav)
        .args(["-l", language, "-nt", "-np", "-t", &threads.to_string()])
        .args(how)
        .creation_flags(NO_WINDOW)
        .output()
        .ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}
