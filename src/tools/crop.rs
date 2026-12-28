//! What part of a picture is kept, and the frame that is dragged to choose it.
//! In parts of the picture, not pixels: the preview is smaller than the file.

use crate::layout::RectF;

/// The whole of a side.
pub const ALL: u16 = 10_000;
/// The least the frame can be, on each side.
const LEAST: u16 = 200;
/// How near the frame's edge a press takes hold of it, in DIPs.
const GRIP: f32 = 10.0;

/// Left, top, right and bottom, each from 0 to `ALL`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub l: u16,
    pub t: u16,
    pub r: u16,
    pub b: u16,
}

pub const WHOLE: Frame = Frame { l: 0, t: 0, r: ALL, b: ALL };

/// What to make of a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edit {
    pub crop: Frame,
    /// Percent of what the crop leaves.
    pub size: u8,
    /// Percent, for a JPG.
    pub quality: u8,
}

impl Default for Edit {
    fn default() -> Self {
        Edit { crop: WHOLE, size: 100, quality: 85 }
    }
}

impl Edit {
    /// What is left of `size` pixels.
    pub fn scaled(&self, (w, h): (u32, u32)) -> (u32, u32) {
        let of = |v: u32| ((u64::from(v) * u64::from(self.size) + 50) / 100).max(1) as u32;
        (of(w), of(h))
    }
}

/// The frame in pixels: where it begins and its size, never nothing.
pub fn cut(f: Frame, (w, h): (u32, u32)) -> ((u32, u32), (u32, u32)) {
    let side = |from: u16, to: u16, len: u32| {
        let px = |v: u16| ((u64::from(v) * u64::from(len) + u64::from(ALL) / 2) / u64::from(ALL)) as u32;
        let from = px(from).min(len.saturating_sub(1));
        (from, px(to).clamp(from + 1, len.max(from + 1)) - from)
    };
    let ((x, w), (y, h)) = (side(f.l, f.r, w), side(f.t, f.b, h));
    ((x, y), (w, h))
}

/// The frame as it is on the preview at `r`.
pub fn shown(f: Frame, r: RectF) -> RectF {
    let part = |v: u16| f32::from(v) / f32::from(ALL);
    RectF { x: r.x + part(f.l) * r.w, y: r.y + part(f.t) * r.h, w: part(f.r - f.l) * r.w, h: part(f.b - f.t) * r.h }
}

/// A drag of the frame: which sides follow the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    /// Left or right, and top or bottom: -1, 0 for neither, 1.
    side: (i8, i8),
    /// Neither: all of it moves.
    moves: bool,
    from: (f32, f32),
    was: Frame,
}

impl Drag {
    /// What a press at `x`, `y` takes hold of, with the preview at `r`.
    pub fn begin(f: Frame, r: RectF, x: f32, y: f32) -> Option<Drag> {
        let near = RectF { x: r.x - GRIP, y: r.y - GRIP, w: r.w + 2.0 * GRIP, h: r.h + 2.0 * GRIP };
        if !near.contains(x, y) || r.w <= 0.0 || r.h <= 0.0 {
            return None;
        }
        let s = shown(f, r);
        // In a small frame the nearer of two sides.
        let side = |v: f32, from: f32, len: f32| {
            let (a, b) = ((v - from).abs(), (v - from - len).abs());
            if a.min(b) > GRIP { 0 } else if a < b { -1 } else { 1 }
        };
        let inside = |v: f32, from: f32, len: f32| v >= from - GRIP && v <= from + len + GRIP;
        let on = inside(x, s.x, s.w) && inside(y, s.y, s.h);
        let side = if on { (side(x, s.x, s.w), side(y, s.y, s.h)) } else { (0, 0) };
        let drag = |side, moves, was| Some(Drag { side, moves, from: (x, y), was });
        if side != (0, 0) {
            return drag(side, false, f);
        }
        // The whole picture can't be moved: a new frame, as outside of one.
        if on && f != WHOLE {
            return drag((0, 0), true, f);
        }
        let at = |v: f32, from: f32, len: f32| ((v - from) / len * f32::from(ALL)).clamp(0.0, f32::from(ALL)) as u16;
        let (l, t) = (at(x, r.x, r.w), at(y, r.y, r.h));
        drag((1, 1), false, Frame { l, t, r: l, b: t })
    }

    /// The frame with the pointer at `x`, `y`.
    pub fn to(&self, r: RectF, x: f32, y: f32) -> Frame {
        let all = i32::from(ALL);
        let by = |now: f32, from: f32, len: f32| ((now - from) / len.max(1.0) * f32::from(ALL)).clamp(-2.0 * f32::from(ALL), 2.0 * f32::from(ALL)) as i32;
        let along = |(from, to): (u16, u16), side: i8, by: i32| {
            let (from, to) = (i32::from(from), i32::from(to));
            let (a, b) = match side {
                _ if self.moves => {
                    let by = by.clamp(-from, all - to);
                    (from + by, to + by)
                }
                0 => (from, to),
                -1 => (from + by, to),
                _ => (from, to + by),
            };
            // Pulled past its other side it turns over.
            let (a, b) = (a.min(b).clamp(0, all), a.max(b).clamp(0, all));
            if b - a >= i32::from(LEAST) {
                return (a as u16, b as u16);
            }
            let a = a.min(all - i32::from(LEAST));
            (a as u16, a as u16 + LEAST)
        };
        let (l, right) = along((self.was.l, self.was.r), self.side.0, by(x, self.from.0, r.w));
        let (t, b) = along((self.was.t, self.was.b), self.side.1, by(y, self.from.1, r.h));
        Frame { l, t, r: right, b }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: RectF = RectF { x: 100.0, y: 50.0, w: 200.0, h: 100.0 };
    const HALF: Frame = Frame { l: 2500, t: 2500, r: 7500, b: 7500 };

    fn drag(f: Frame, from: (f32, f32), to: (f32, f32)) -> Frame {
        Drag::begin(f, R, from.0, from.1).unwrap().to(R, to.0, to.1)
    }

    #[test]
    fn corners_and_sides_follow_the_pointer() {
        assert_eq!(drag(WHOLE, (100.0, 50.0), (150.0, 75.0)), Frame { l: 2500, t: 2500, ..WHOLE });
        assert_eq!(drag(WHOLE, (300.0, 100.0), (200.0, 0.0)), Frame { r: 5000, ..WHOLE });
        assert_eq!(drag(HALF, (200.0, 125.0), (200.0, 140.0)), Frame { b: 9000, ..HALF });
    }

    #[test]
    fn inside_it_moves_and_stays_on_the_picture() {
        assert_eq!(drag(HALF, (200.0, 100.0), (220.0, 90.0)), Frame { l: 3500, t: 1500, r: 8500, b: 6500 });
        assert_eq!(drag(HALF, (200.0, 100.0), (900.0, 900.0)), Frame { l: 5000, t: 5000, r: ALL, b: ALL });
    }

    #[test]
    fn a_new_frame_begins_outside_or_on_the_whole_picture() {
        assert_eq!(drag(WHOLE, (150.0, 75.0), (250.0, 125.0)), HALF);
        // Drawn from the bottom right as well.
        assert_eq!(drag(WHOLE, (250.0, 125.0), (150.0, 75.0)), HALF);
        assert_eq!(drag(HALF, (120.0, 60.0), (130.0, 66.0)), Frame { l: 1000, t: 1000, r: 1500, b: 1600 });
        assert_eq!(Drag::begin(HALF, R, 50.0, 50.0), None);
    }

    #[test]
    fn it_is_never_too_small_to_take_hold_of() {
        let f = drag(HALF, (150.0, 100.0), (250.0, 100.0));
        assert_eq!((f.r - f.l, f.t, f.b), (LEAST, 2500, 7500));
        // A click makes one as well, even in the corner.
        let f = drag(Frame { l: 0, t: 0, r: 5000, b: 5000 }, (300.0, 150.0), (300.0, 150.0));
        assert_eq!(f, Frame { l: ALL - LEAST, t: ALL - LEAST, r: ALL, b: ALL });
    }

    #[test]
    fn what_is_cut_lies_within_the_picture() {
        assert_eq!(cut(WHOLE, (1601, 1)), ((0, 0), (1601, 1)));
        assert_eq!(cut(HALF, (400, 200)), ((100, 50), (200, 100)));
        for f in [HALF, Frame { l: 9800, t: 9800, r: ALL, b: ALL }, Frame { l: 0, t: 0, r: LEAST, b: LEAST }] {
            for (w, h) in [(1, 1), (3, 2), (50_000, 7)] {
                let ((x, y), (cw, ch)) = cut(f, (w, h));
                assert!(cw > 0 && ch > 0 && x + cw <= w && y + ch <= h, "{f:?} of {w} x {h}");
            }
        }
        assert_eq!(Edit { size: 10, ..Edit::default() }.scaled((4, 1000)), (1, 100));
    }
}
