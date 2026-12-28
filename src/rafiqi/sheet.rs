//! Cuts a sheet (one picture with a row of figures on plain magenta or green)
//! into the frames of a movement: each figure is found, put on the same
//! ground and made as tall as the built-in ones.

use super::art::STANDS;
use super::custom::{Picture, fit};

/// What stays in its place from frame to frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fixed {
    Feet,
    /// Walking: the feet go to and fro.
    Head,
    All,
}

/// How the figures of a sheet are to be put.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    /// How tall the first one is, where 1 is him standing.
    pub tall: f32,
    pub fixed: Fixed,
    /// How much of a jump is kept.
    pub jump: f32,
}

/// Fewer than this and it is a picture of one figure, not a sheet.
const FEWEST: usize = 3;
const MOST: usize = 16;
/// A pixel this solid belongs to a figure.
const SOLID: u8 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ground {
    Magenta,
    Green,
}

/// The plain background, told by the top corners.
fn ground((w, _): (u32, u32), px: &[u8]) -> Option<Ground> {
    let right = (w.checked_sub(1)? * 4) as usize;
    let at = |i: usize| px.get(i..i + 3).map(|p| (i32::from(p[2]), i32::from(p[1]), i32::from(p[0])));
    let is = |(r, g, b): (i32, i32, i32)| {
        if r.min(b) - g > 100 {
            Some(Ground::Magenta)
        } else if g - r.max(b) > 100 {
            Some(Ground::Green)
        } else {
            None
        }
    };
    let (a, b) = (is(at(0)?)?, is(at(right)?)?);
    (a == b).then_some(a)
}

/// Takes the background out of opaque BGRA, leaving premultiplied pixels with
/// clean edges. `false` if it has none that is plain.
pub fn key(size: (u32, u32), px: &mut [u8]) -> bool {
    let Some(ground) = ground(size, px) else { return false };
    for p in px.chunks_exact_mut(4) {
        let (b, g, r) = (f32::from(p[0]), f32::from(p[1]), f32::from(p[2]));
        let much = match ground {
            Ground::Magenta => r.min(b) - g,
            Ground::Green => g - r.max(b),
        };
        let back = ((much / 250.0 - 0.12) / 0.7).clamp(0.0, 1.0);
        let left = 1.0 - back;
        // Premultiplied is just what the background didn't give.
        let (mut b, mut g, mut r) = match ground {
            Ground::Magenta => (b - 255.0 * back, g, r - 255.0 * back),
            Ground::Green => (b, g - 255.0 * back, r),
        };
        // And its glow on him.
        match ground {
            Ground::Magenta => {
                let over = (r.min(b) - g).max(0.0);
                r -= over;
                b -= over;
            }
            Ground::Green => g = g.min(r.max(b)),
        }
        let alpha = left * 255.0;
        for (to, v) in p.iter_mut().zip([b, g, r, alpha]) {
            *to = v.clamp(0.0, alpha) as u8;
        }
    }
    true
}

/// A patch of solid pixels: how many, and its box (left, top, right, bottom;
/// the last two outside).
#[derive(Clone, Copy, Debug)]
struct Patch {
    count: usize,
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
}

impl Patch {
    fn middle(&self) -> f32 {
        (self.left + self.right) as f32 / 2.0
    }
}

/// The patches, and for each pixel which it is in (from 1 on).
fn patches((w, h): (u32, u32), px: &[u8]) -> (Vec<Patch>, Vec<u32>) {
    let mut of = vec![0u32; (w * h) as usize];
    let mut found = Vec::new();
    let mut open = Vec::new();
    let solid = |i: usize| px[i * 4 + 3] > SOLID;
    for start in 0..of.len() {
        if of[start] != 0 || !solid(start) {
            continue;
        }
        let id = found.len() as u32 + 1;
        let mut patch = Patch { count: 0, left: w, top: h, right: 0, bottom: 0 };
        of[start] = id;
        open.push(start as u32);
        while let Some(i) = open.pop() {
            let (x, y) = (i % w, i / w);
            patch.count += 1;
            patch.left = patch.left.min(x);
            patch.top = patch.top.min(y);
            patch.right = patch.right.max(x + 1);
            patch.bottom = patch.bottom.max(y + 1);
            for ny in y.saturating_sub(1)..(y + 2).min(h) {
                for nx in x.saturating_sub(1)..(x + 2).min(w) {
                    let n = (ny * w + nx) as usize;
                    if of[n] == 0 && solid(n) {
                        of[n] = id;
                        open.push(n as u32);
                    }
                }
            }
        }
        found.push(patch);
    }
    (found, of)
}

/// The figures from left to right, each with its patches (a hand or a lamp
/// apart from the body goes to the nearest). `None` if it isn't a row of them.
fn figures(found: &[Patch]) -> Option<Vec<Vec<usize>>> {
    let largest = found.iter().map(|p| p.count).max()?;
    let mut main: Vec<usize> = (0..found.len()).filter(|&i| found[i].count * 5 > largest * 2).collect();
    if !(FEWEST..=MOST).contains(&main.len()) {
        return None;
    }
    main.sort_by_key(|&i| found[i].left);
    let mut all: Vec<Vec<usize>> = main.iter().map(|&i| vec![i]).collect();
    for (i, p) in found.iter().enumerate() {
        if p.count <= 30 || main.contains(&i) {
            continue;
        }
        let far = |m: &usize| (found[*m].middle() - p.middle()).abs();
        if let Some(near) = (0..main.len()).min_by(|a, b| far(&main[*a]).total_cmp(&far(&main[*b]))) {
            all[near].push(i);
        }
    }
    Some(all)
}

/// The frames of a sheet whose background `key` has taken out, all of one
/// size and at the scale at which he stands `STANDS` tall.
pub fn cut((w, h): (u32, u32), px: &[u8], plan: Plan) -> Option<Vec<Picture>> {
    let (found, of) = patches((w, h), px);
    let figures = figures(&found)?;
    struct One {
        area: Patch,
        anchor: f32,
        picture: Picture,
    }
    let mut ones = Vec::new();
    for parts in &figures {
        let mut area = found[parts[0]];
        for p in parts.iter().map(|&i| found[i]) {
            area.left = area.left.min(p.left);
            area.top = area.top.min(p.top);
            area.right = area.right.max(p.right);
            area.bottom = area.bottom.max(p.bottom);
        }
        // His soft edge is just outside.
        let own = |x: u32, y: u32| {
            let near = |x: u32, y: u32| parts.contains(&(of[(y * w + x) as usize] as usize).wrapping_sub(1));
            near(x, y) || (y.saturating_sub(1)..(y + 2).min(h)).any(|ny| (x.saturating_sub(1)..(x + 2).min(w)).any(|nx| near(nx, ny)))
        };
        let (iw, ih) = (area.right - area.left, area.bottom - area.top);
        let body = found[parts[0]];
        let rows = match plan.fixed {
            Fixed::Feet => body.bottom - (body.bottom - body.top).div_ceil(12)..body.bottom,
            Fixed::Head => body.top..body.top + (body.bottom - body.top) * 35 / 100,
            Fixed::All => body.top..body.bottom,
        };
        let (mut from, mut to) = (w, 0);
        let mut one = vec![0u8; (iw * ih * 4) as usize];
        for y in area.top..area.bottom {
            for x in area.left..area.right {
                let i = ((y * w + x) * 4) as usize;
                if px[i + 3] == 0 || !own(x, y) {
                    continue;
                }
                let at = (((y - area.top) * iw + x - area.left) * 4) as usize;
                one[at..at + 4].copy_from_slice(&px[i..i + 4]);
                if rows.contains(&y) && px[i + 3] > SOLID {
                    (from, to) = (from.min(x), to.max(x + 1));
                }
            }
        }
        ones.push(One { area, anchor: (from + to) as f32 / 2.0, picture: ((iw, ih), one) });
    }
    let first = found[figures[0][0]];
    let scale = STANDS as f32 * plan.tall / (first.bottom - first.top) as f32;
    let floor = ones.iter().map(|o| o.area.bottom).max()?;
    let lift = |o: &One| ((floor - o.area.bottom) as f32 * scale * plan.jump).round() as u32;
    let half = ones.iter().map(|o| (o.anchor - o.area.left as f32).max(o.area.right as f32 - o.anchor)).fold(0.0, f32::max) * scale;
    let width = 2 * (half.ceil() as u32 + 1);
    let sized: Vec<(Picture, u32, f32)> = ones
        .iter()
        .map(|o| {
            let longer = o.picture.0.0.max(o.picture.0.1);
            let small = fit(&o.picture, ((longer as f32 * scale).round() as u32).max(1));
            (small, lift(o), (o.anchor - o.area.left as f32) * scale)
        })
        .collect();
    let height = sized.iter().map(|(p, up, _)| p.0.1 + up).max()?;
    Some(
        sized
            .into_iter()
            .map(|(((pw, ph), one), up, anchor)| {
                let mut out = vec![0u8; (width * height * 4) as usize];
                let left = (width as f32 / 2.0 - anchor).round().max(0.0) as u32;
                let top = height - up - ph;
                let keep = pw.min(width - left.min(width));
                for y in 0..ph {
                    let from = (y * pw * 4) as usize;
                    let to = (((top + y) * width + left) * 4) as usize;
                    out[to..to + (keep * 4) as usize].copy_from_slice(&one[from..from + (keep * 4) as usize]);
                }
                ((width, height), out)
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAGENTA: [u8; 4] = [255, 0, 255, 255];
    const BLUE: [u8; 4] = [120, 40, 30, 255];
    const PLAN: Plan = Plan { tall: 1.0, fixed: Fixed::Feet, jump: 0.5 };

    /// Magenta with blue boxes (left, top, width, height) on it.
    fn sheet(size: (u32, u32), boxes: &[(u32, u32, u32, u32)]) -> Vec<u8> {
        let mut px = MAGENTA.repeat((size.0 * size.1) as usize);
        for &(l, t, w, h) in boxes {
            for y in t..t + h {
                for x in l..l + w {
                    let i = ((y * size.0 + x) * 4) as usize;
                    px[i..i + 4].copy_from_slice(&BLUE);
                }
            }
        }
        px
    }

    #[test]
    fn a_plain_background_goes_and_he_stays_as_he_is() {
        let mut px = sheet((9, 3), &[(4, 1, 2, 2)]);
        assert!(key((9, 3), &mut px));
        assert_eq!(&px[..4], &[0; 4]);
        let i = ((9 + 4) * 4) as usize;
        assert_eq!(&px[i..i + 4], &BLUE);
        let mut grey = [90u8, 90, 90, 255].repeat(6);
        assert!(!key((3, 2), &mut grey), "that isn't one");
    }

    #[test]
    fn a_row_of_figures_becomes_frames_of_one_size() {
        let size = (400, 100);
        // The third jumps; something small flies beside the first.
        let mut px = sheet(size, &[(20, 20, 20, 68), (110, 20, 20, 68), (200, 0, 20, 68), (290, 20, 20, 68), (44, 20, 8, 8)]);
        assert!(key(size, &mut px));
        let frames = cut(size, &px, PLAN).expect("four figures");
        assert_eq!(frames.len(), 4);
        assert!(frames.iter().all(|f| f.0 == frames[0].0 && f.1.len() == (f.0.0 * f.0.1 * 4) as usize));
        // Five times as large, and half of the jump of 20.
        assert_eq!(frames[0].0.1, STANDS + 50);
        let bottom = |f: &Picture| (0..f.0.1).rfind(|y| (0..f.0.0).any(|x| f.1[((y * f.0.0 + x) * 4 + 3) as usize] > 0)).unwrap();
        assert_eq!(bottom(&frames[0]) - bottom(&frames[2]), 50);
        let solid = |f: &Picture| f.1.chunks_exact(4).filter(|p| p[3] > 0).count();
        assert!(solid(&frames[0]) > solid(&frames[1]), "what flies beside him is his");
    }

    #[test]
    fn a_picture_of_one_figure_is_no_sheet() {
        let mut px = sheet((60, 60), &[(20, 10, 20, 40)]);
        assert!(key((60, 60), &mut px));
        assert!(cut((60, 60), &px, PLAN).is_none());
    }
}
