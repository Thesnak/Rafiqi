//! The user's own Rafiqi: pictures in `data\rafiqi\`, one for each thing he
//! does. A picture with a row of figures is a sheet and becomes that movement
//! (`sheet.rs`); one of a single figure is moved a little instead. The plain
//! background is taken out. Without any, the built-in one is used.

use std::f32::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use super::Move;
use super::art::STANDS;
use super::sheet::{self, Fixed, Plan};
use crate::config::data_dir;
use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::render::image::decode_pixels;

pub type Picture = ((u32, u32), Vec<u8>);

/// What every prompt ends with, so that he can be cut out.
macro_rules! plain {
    () => {
        " Bold clean dark outlines, flat colours with soft shading. Plain solid pure magenta (#FF00FF) background, \
no shadow, no floor line, no pink on the character, no text, no numbers, no frames or borders."
    };
}

/// A movement: a row of `count` figures of the standing one.
macro_rules! row {
    ($count:literal, $does:expr) => {
        concat!(
            "Animation sprite sheet of exactly the same cartoon character as in the first attached picture, redrawn in the \
identical art style: same face, hair, clothes, colours, outlines, and exactly the same tall proportions, never shorter, \
never chubbier. If a second picture is attached, it is a photo, only to keep the face true. One single horizontal row of ",
            $count,
            " small whole figures, evenly spaced with wide empty gaps, none touching or overlapping, all drawn at the same scale \
on the same invisible ground line. ",
            $does,
            " Whole body visible in each.",
            plain!()
        )
    };
}

/// A picture's file name (without extension), its name on screen and the
/// prompt to make it with.
pub const POSES: [(&str, &str, &str); 7] = [
    (
        "idle",
        k!("Standing (first, with your photo)"),
        concat!(
            "Full-body 2D cartoon mascot of the person in the attached photo, flattering and clearly recognisable: same face \
shape, hair and hairline, eyebrows, eyes, nose, beard if there is one, and skin tone. Tall heroic proportions: small head, \
about one seventh of the height, long legs, broad shoulders, narrow waist, fit and athletic, never short, never chubby. \
[Describe the clothes here, for example: a fitted navy suit, a light blue shirt with open collar, a black belt, black \
leather shoes and a wristwatch.] Standing relaxed, facing the viewer, a warm friendly smile. Whole body visible from hair \
to shoes, centered with margin all around. Portrait image.",
            plain!()
        ),
    ),
    (
        "walk",
        k!("Walking"),
        row!(
            "8",
            "He walks to the RIGHT, seen from the side in profile: 8 consecutive frames of one smooth looping walk cycle \
(contact, down, passing, up, then the same with the other leg), arms swinging opposite to the legs, relaxed smile."
        ),
    ),
    (
        "wave",
        k!("Waving"),
        row!(
            "8",
            "He faces the viewer with his feet planted and waves hello: 8 consecutive frames of one smooth looping wave with one \
raised hand, the hand moving left and right, cheerful smile, the other arm relaxed at his side."
        ),
    ),
    (
        "talk",
        k!("Talking"),
        row!(
            "8",
            "He faces the viewer with his feet planted and talks in a friendly way: 8 consecutive frames of a smooth loop, his \
mouth opening and closing and one hand gesturing gently in front of his chest, elbows close to the body."
        ),
    ),
    (
        "celebrate",
        k!("Cheering"),
        row!(
            "8",
            "He faces the viewer and celebrates: 8 consecutive frames of one smooth looping joyful jump: standing, crouching, \
jumping up with both arms raised high, at the top with his feet well above the ground, coming down, landing. Big happy \
smile, no confetti."
        ),
    ),
    (
        "read",
        k!("Reading"),
        row!(
            "4",
            "He sits cross-legged on the ground facing the viewer, calmly reading a dark green book held open in both hands in \
front of his chest, looking down at it: 4 nearly identical consecutive frames of a quiet loop, only his eyes and head move \
slightly and once he blinks. No carpet, no letters on the book."
        ),
    ),
    (
        "desk",
        k!("At the desk"),
        row!(
            "4",
            "Seen from the side, facing right, he sits on a simple black office chair at a small narrow wooden desk and types on \
an open grey laptop: 4 nearly identical consecutive frames of a quiet typing loop, only his hands and head move slightly. \
Whole chair and desk visible; the background shows between the legs of the chair and under the desk too."
        ),
    ),
];

/// How the figures of a movement stand, as in `scripts/make-rafiqi.py`.
fn plan(pose: &str) -> Option<Plan> {
    let (tall, fixed, jump) = match pose {
        "walk" => (0.99, Fixed::Head, 0.0),
        "wave" | "talk" => (1.0, Fixed::Feet, 0.0),
        "celebrate" => (0.98, Fixed::All, 0.35),
        "read" => (0.56, Fixed::Feet, 0.0),
        "desk" => (0.75, Fixed::All, 0.0),
        _ => return None,
    };
    Some(Plan { tall, fixed, jump })
}

pub fn dir() -> PathBuf {
    data_dir().join("rafiqi")
}

/// The file the user put there for `pose`, if any.
pub fn file(pose: &str) -> Option<PathBuf> {
    ["png", "jpg", "jpeg", "webp"].iter().map(|e| dir().join(format!("{pose}.{e}"))).find(|p| p.is_file())
}

/// Moves the user's pictures aside, into a folder of their own each time:
/// none is deleted.
pub fn put_aside() {
    let Some(aside) = (1..1000).map(|n| dir().join(format!("old-{n}"))).find(|p| !p.exists()) else { return };
    for (pose, ..) in POSES {
        while let Some(from) = file(pose) {
            let Some(name) = from.file_name() else { break };
            if std::fs::create_dir_all(&aside).and_then(|()| std::fs::rename(&from, aside.join(name))).is_err() {
                return;
            }
        }
    }
}

/// The user's picture for `pose`, cut out and trimmed; `None` when there is
/// none or it can't be read.
pub fn cut(pose: &str) -> Option<Picture> {
    let bytes = std::fs::read(file(pose)?).ok()?;
    let (w, h, mut px) = decode_pixels(&bytes, 1024).ok()?;
    sheet::key((w, h), &mut px);
    trim((w, h), &px)
}

/// Him standing, `height` tall: the user's own picture, else the built-in one.
pub fn portrait(height: u32) -> Option<Picture> {
    cut("idle").map(|p| fit(&p, height)).or_else(|| {
        let (w, h, px) = decode_pixels(super::art::IDLE[0], height).ok()?;
        Some(((w, h), px))
    })
}

/// Cutting a sheet takes a moment, so what came out is kept beside it:
/// (the sheet's length and time, frames, width, height), then the pixels.
const HEAD: usize = 5 * 8;

fn kept_file(pose: &str) -> PathBuf {
    dir().join("cut").join(format!("{pose}.frames"))
}

/// Which version of `file` this is.
fn stamp(file: &Path) -> Option<[u64; 2]> {
    let about = file.metadata().ok()?;
    let at = about.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some([about.len(), at.as_millis() as u64])
}

fn pack(stamp: [u64; 2], frames: &[Picture]) -> Vec<u8> {
    let (w, h) = frames.first().map_or((0, 0), |f| f.0);
    let head = [stamp[0], stamp[1], frames.len() as u64, w.into(), h.into()];
    head.iter().flat_map(|n| n.to_le_bytes()).chain(frames.iter().flat_map(|f| f.1.iter().copied())).collect()
}

/// The frames in `bytes`, if they are whole and of this version of the sheet.
fn unpack(stamp: [u64; 2], bytes: &[u8]) -> Option<Vec<Picture>> {
    let (head, rest) = bytes.split_at_checked(HEAD)?;
    let mut n = head.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap_or_default()));
    if [n.next()?, n.next()?] != stamp {
        return None;
    }
    let (count, w, h) = (n.next()?, u32::try_from(n.next()?).ok()?, u32::try_from(n.next()?).ok()?);
    let one = usize::try_from(u64::from(w).checked_mul(h.into())?.checked_mul(4)?).ok()?;
    if count == 0 {
        return Some(Vec::new());
    }
    let whole = one > 0 && rest.len() % one == 0 && (rest.len() / one) as u64 == count;
    whole.then(|| rest.chunks_exact(one).map(|px| ((w, h), px.to_vec())).collect())
}

/// The user's pictures as they are now: which version of each pose there is.
pub type Look = [Option<[u64; 2]>; POSES.len()];

pub fn look() -> Look {
    POSES.map(|(pose, ..)| stamp(&file(pose)?))
}

/// What was cut from the user's picture for `pose`: no frames if it is no
/// sheet, `None` as long as nobody has looked (`prepare`).
fn looked_at(pose: &str) -> Option<Vec<Picture>> {
    let stamp = stamp(&file(pose)?)?;
    unpack(stamp, &std::fs::read(kept_file(pose)).ok()?)
}

/// The poses whose picture nobody has looked at yet.
fn waiting() -> impl Iterator<Item = &'static str> {
    POSES.iter().map(|p| p.0).filter(|pose| plan(pose).is_some() && file(pose).is_some() && looked_at(pose).is_none())
}

/// Cuts what is waiting. That takes seconds, so never on the UI thread.
fn prepare() {
    for pose in waiting() {
        let (Some(plan), Some(file)) = (plan(pose), file(pose)) else { continue };
        let Some(stamp) = stamp(&file) else { continue };
        // One that can't be read is kept as "no sheet", or it would wait for ever.
        let frames = std::fs::read(&file).ok().and_then(|b| decode_pixels(&b, 4096).ok()).and_then(|(w, h, mut px)| {
            sheet::key((w, h), &mut px);
            sheet::cut((w, h), &px, plan)
        });
        let kept = pack(stamp, &frames.unwrap_or_default());
        if let Err(e) = std::fs::create_dir_all(dir().join("cut")).and_then(|()| std::fs::write(kept_file(pose), kept)) {
            log::debug(&format!("rafiqi's frames weren't kept: {e}"));
        }
    }
}

/// Has new sheets cut on a thread, once for each look, and says so after it.
pub fn prepare_later(tx: &EventSender) {
    static TRIED: Mutex<Option<Look>> = Mutex::new(None);
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let look = look();
    {
        let Ok(mut tried) = TRIED.lock() else { return };
        if *tried == Some(look) || waiting().next().is_none() {
            return;
        }
        *tried = Some(look);
    }
    let tx = tx.clone();
    crate::net::spawn("rafiqi look", move || {
        let _one = ONE_AT_A_TIME.lock();
        prepare();
        tx.send(AppEvent::RafiqiCut);
    });
}

/// The user's frames for `pose` with him standing `height` tall: from its
/// sheet, else made from one picture of it or of him standing. `None` when
/// the built-in ones are to be used.
pub fn movement(pose: &str, movement: Move, height: u32) -> Option<Vec<Picture>> {
    let looked = looked_at(pose);
    if let Some(frames) = looked.as_ref().filter(|f| !f.is_empty()) {
        let factor = height as f32 / STANDS as f32;
        let sized = |f: &Picture| fit(f, ((f.0.0.max(f.0.1) as f32 * factor).round() as u32).max(1));
        return Some(frames.iter().map(sized).collect());
    }
    // One nobody has looked at may be a whole row of him: he stands till then.
    let own = if looked.is_some() || plan(pose).is_none() { cut(pose) } else { None };
    let one = own.or_else(|| cut("idle"))?;
    // As tall as in the sheets, which leave no room to hop.
    if movement == Move::Idle && POSES.iter().any(|p| looked_at(p.0).is_some_and(|f| !f.is_empty())) {
        return Some(vec![fit(&one, height)]);
    }
    Some(frames(&one, movement, height))
}

/// The picture without its empty margins; `None` if nothing is left.
fn trim((w, h): (u32, u32), px: &[u8]) -> Option<Picture> {
    let solid = |x: u32, y: u32| px[((y * w + x) * 4 + 3) as usize] > 16;
    let left = (0..w).find(|&x| (0..h).any(|y| solid(x, y)))?;
    let right = (0..w).rfind(|&x| (0..h).any(|y| solid(x, y)))?;
    let top = (0..h).find(|&y| (0..w).any(|x| solid(x, y)))?;
    let bottom = (0..h).rfind(|&y| (0..w).any(|x| solid(x, y)))?;
    let (nw, nh) = (right - left + 1, bottom - top + 1);
    let mut out = Vec::with_capacity((nw * nh * 4) as usize);
    for y in top..=bottom {
        let from = ((y * w + left) * 4) as usize;
        out.extend_from_slice(&px[from..from + (nw * 4) as usize]);
    }
    Some(((nw, nh), out))
}

/// Made `height` tall (and no wider than that), averaging the pixels.
pub fn fit(((w, h), px): &Picture, height: u32) -> Picture {
    let (w, h) = (*w, *h);
    let scale = (height as f32 / h as f32).min(height as f32 / w as f32);
    let (nw, nh) = (((w as f32 * scale) as u32).max(1), ((h as f32 * scale) as u32).max(1));
    let span = |i: u32, from: u32, to: u32| {
        let a = (u64::from(i) * u64::from(from) / u64::from(to)) as u32;
        let b = (u64::from(i + 1) * u64::from(from) / u64::from(to)) as u32;
        a..b.max(a + 1).min(from)
    };
    let mut out = Vec::with_capacity((nw * nh * 4) as usize);
    for y in 0..nh {
        for x in 0..nw {
            let (mut sum, mut n) = ([0u32; 4], 0u32);
            for sy in span(y, h, nh) {
                for sx in span(x, w, nw) {
                    let at = ((sy * w + sx) * 4) as usize;
                    for (s, v) in sum.iter_mut().zip(&px[at..at + 4]) {
                        *s += u32::from(*v);
                    }
                    n += 1;
                }
            }
            out.extend(sum.map(|s| (s / n.max(1)) as u8));
        }
    }
    ((nw, nh), out)
}

/// Where he is in frame `k` of 8: how far to the side, and how far up, as
/// parts of the room kept for each.
fn offset(movement: Move, k: usize) -> (f32, f32) {
    let t = k as f32 / 8.0;
    match movement {
        Move::Idle => (0.0, 0.0),
        Move::Wave => ((2.0 * PI * t).sin(), 0.0),
        Move::Talk => (0.0, 0.35 * (2.0 * PI * t).sin().abs()),
        Move::Celebrate => (0.0, (2.0 * PI * t).sin().abs()),
    }
}

/// The frames of `movement` made from one picture, `height` tall with the
/// room to move in.
pub fn frames(cut: &Picture, movement: Move, height: u32) -> Vec<Picture> {
    let (hop, sway) = (height / 14, height / 24);
    let ((w, h), px) = fit(cut, height - hop);
    let size = (w + 2 * sway, height);
    let count = if movement == Move::Idle { 1 } else { 8 };
    (0..count)
        .map(|k| {
            let (side, up) = offset(movement, k);
            let left = (sway as f32 * (1.0 + side)).round() as u32;
            // His feet are at the bottom when he stands.
            let top = (height - h).saturating_sub((hop as f32 * up).round() as u32);
            let mut out = vec![0u8; (size.0 * size.1 * 4) as usize];
            for y in 0..h {
                let from = (y * w * 4) as usize;
                let to = (((top + y) * size.0 + left) * 4) as usize;
                out[to..to + (w * 4) as usize].copy_from_slice(&px[from..from + (w * 4) as usize]);
            }
            (size, out)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const MAGENTA: [u8; 4] = [255, 0, 255, 255];
    const RED: [u8; 4] = [0, 0, 255, 255];

    #[test]
    fn a_plain_background_is_taken_out_and_the_rest_trimmed() {
        for back in [GREEN, MAGENTA] {
            let mut px = [back, back, back, back, RED, back].concat();
            sheet::key((3, 2), &mut px);
            assert_eq!(trim((3, 2), &px), Some(((1, 1), RED.to_vec())));
        }
    }

    #[test]
    fn a_picture_without_a_plain_background_is_left_alone() {
        let before = [RED, GREEN].concat();
        let mut px = before.clone();
        sheet::key((2, 1), &mut px);
        assert_eq!(px, before);
        assert_eq!(trim((1, 1), &[0; 4]), None, "nothing to show");
    }

    #[test]
    fn one_picture_gives_frames_of_one_size_that_move() {
        let cut: Picture = ((10, 40), RED.repeat(400));
        let still = frames(&cut, Move::Idle, 168);
        let hop = frames(&cut, Move::Celebrate, 168);
        assert_eq!((still.len(), hop.len()), (1, 8));
        assert!(hop.iter().all(|f| f.0 == still[0].0 && f.0.1 == 168));
        assert_ne!(hop[0].1, hop[2].1);
    }

    #[test]
    fn each_prompt_asks_for_a_background_that_can_be_taken_out() {
        assert!(POSES.iter().all(|p| p.2.contains("#FF00FF") && !p.2.contains("  ")));
        assert!(POSES.iter().skip(1).all(|p| plan(p.0).is_some() && p.2.contains("One single horizontal row")));
    }

    #[test]
    fn the_guides_have_the_prompts_the_app_gives() {
        for guide in ["own-look.md", "own-look.ar.md"] {
            let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("docs").join(guide)).expect(guide);
            for (pose, _, prompt) in POSES {
                assert!(text.contains(prompt), "{pose} in {guide}");
            }
        }
    }

    #[test]
    fn kept_frames_count_only_for_the_same_sheet() {
        let frames: Vec<Picture> = vec![((2, 1), vec![1; 8]), ((2, 1), vec![2; 8])];
        let kept = pack([7, 8], &frames);
        assert_eq!(unpack([7, 8], &kept), Some(frames));
        assert_eq!(unpack([7, 9], &kept), None, "it was changed");
        assert_eq!(unpack([7, 8], &kept[..kept.len() - 1]), None, "cut short");
        assert_eq!(unpack([7, 8], &[]), None);
        assert_eq!(unpack([7, 8], &pack([7, 8], &[])), Some(Vec::new()), "no sheet, and known to be none");
    }

    #[test]
    #[ignore = "draws a picture: the look in the folder NP_LOOK"]
    fn picture_own_look() {
        let Some(from) = std::env::var_os("NP_LOOK").map(PathBuf::from) else { return };
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        for (pose, ..) in POSES.iter().skip(1) {
            let Some(file) = std::fs::read_dir(&from).unwrap().flatten().map(|e| e.path()).find(|p| p.file_stem().is_some_and(|s| s == *pose)) else { continue };
            let since = std::time::Instant::now();
            let (w, h, mut px) = decode_pixels(&std::fs::read(&file).unwrap(), 4096).unwrap();
            sheet::key((w, h), &mut px);
            let frames = sheet::cut((w, h), &px, plan(pose).unwrap()).expect(pose);
            println!("{pose}: {} of {:?} in {} ms", frames.len(), frames[0].0, since.elapsed().as_millis());
            std::fs::write(from.join(format!("{pose}.bgra")), pack([0, 0], &frames)).unwrap();
        }
    }
}
