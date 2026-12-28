//! The adhan from a sound file of the user's own (`[prayer] adhan_sound`),
//! played by Windows' MCI, and the dialog that file is picked in. None comes
//! with the app.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Media::Multimedia::mciSendStringW;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
use windows::core::{HSTRING, Result, w};

use crate::log;

/// Whether a file was started and not yet stopped.
static OPEN: AtomicBool = AtomicBool::new(false);

/// A file's full path that MCI's command line can hold.
fn usable(path: &str) -> bool {
    !path.contains('"') && std::path::Path::new(path).is_absolute() && !path.starts_with(r"\\")
}

fn send(command: &str) -> bool {
    unsafe { mciSendStringW(&HSTRING::from(command), None, None) == 0 }
}

/// What MCI says about the adhan: its `mode`, `length` or `position`.
fn status(what: &str) -> Option<String> {
    let mut out = [0u16; 64];
    let command = HSTRING::from(format!("status adhan {what}"));
    if unsafe { mciSendStringW(&command, Some(&mut out), None) } != 0 {
        return None;
    }
    let end = out.iter().position(|&c| c == 0).unwrap_or(out.len());
    Some(String::from_utf16_lossy(&out[..end]))
}

/// Plays `path` from its start at `volume` percent; nothing when it is empty
/// or not usable.
pub fn play(path: &str, volume: u8) {
    stop();
    if !usable(path) {
        return;
    }
    // As mpegvideo a WAV file has a volume too.
    if !send(&format!("open \"{path}\" type mpegvideo alias adhan")) {
        log::debug("the adhan file can't be opened");
        return;
    }
    send("set adhan time format milliseconds");
    send(&format!("setaudio adhan volume to {}", u32::from(volume.min(100)) * 10));
    if send("play adhan") {
        OPEN.store(true, Ordering::Relaxed);
    } else {
        log::debug("the adhan file can't be played");
        stop();
    }
}

pub fn stop() {
    OPEN.store(false, Ordering::Relaxed);
    unsafe {
        let _ = mciSendStringW(w!("close adhan"), None, None);
    }
}

/// Whether it can be heard now.
pub fn playing() -> bool {
    OPEN.load(Ordering::Relaxed) && status("mode").is_some_and(|m| m == "playing")
}

/// How much of it is still to come, in ms; 0 when nothing plays.
pub fn left_ms() -> u64 {
    if !playing() {
        return 0;
    }
    let number = |what| status(what).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    number("length").saturating_sub(number("position"))
}

static CHOOSING: AtomicBool = AtomicBool::new(false);
static CHOSEN: Mutex<Option<String>> = Mutex::new(None);

fn pick(sounds: bool) -> Result<String> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM)?;
        if sounds {
            dialog.SetTitle(w!("ملف الأذان"))?;
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("ملفات صوت"), pszSpec: w!("*.mp3;*.wav;*.wma;*.m4a") }])?;
        } else {
            dialog.SetTitle(&windows::core::HSTRING::from(crate::i18n::tr("The app or file the command opens")))?;
        }
        // Fails too when it is closed without a choice.
        dialog.Show(None)?;
        let p = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        Ok(s)
    }
}

/// Shows Windows' dialog on a thread of its own; `chosen` gives the answer.
pub fn choose() {
    open(true);
}

/// The same for any file or program, for a spoken command.
pub fn choose_any() {
    open(false);
}

fn open(sounds: bool) {
    if CHOOSING.swap(true, Ordering::Relaxed) {
        return;
    }
    let spawned = std::thread::Builder::new().name("choose-adhan".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        if let Ok(path) = pick(sounds) {
            *CHOSEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(path);
        }
        CHOOSING.store(false, Ordering::Relaxed);
    });
    if spawned.is_err() {
        CHOOSING.store(false, Ordering::Relaxed);
    }
}

/// Whether the dialog is still up, and the file chosen in it, once.
pub fn chosen() -> (bool, Option<String>) {
    let up = CHOOSING.load(Ordering::Relaxed);
    (up, CHOSEN.lock().unwrap_or_else(|e| e.into_inner()).take())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_full_local_path_is_played() {
        assert!(usable(r"C:\Sounds\adhan.mp3"));
        for p in ["", "adhan.mp3", r"\\server\adhan.mp3", "C:\\a\".mp3"] {
            assert!(!usable(p), "{p}");
        }
    }
}
