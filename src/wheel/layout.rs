//! Where the ring's parts are: the slot under the pointer, the labels' places
//! and the window's place on the screen.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use windows::Foundation::Numerics::Vector2;

use crate::layout::RectI;

/// The ring's width and height, in DIPs.
pub const SIZE: f32 = 260.0;
/// The radius of the middle, where letting go chooses nothing.
pub const HOLE: f32 = 40.0;
/// How far from the centre the icon and words of a slice sit: a little inside
/// the band's middle, where the lower slices have room for the last line.
pub const LABEL_AT: f32 = 84.0;
/// The slices: from where to where they go, from the centre, the space between
/// two along their whole edges, and how round their corners are.
const INNER: f32 = 46.0;
const OUTER: f32 = 124.0;
const GAP: f32 = 5.0;
const CORNER: f32 = 8.0;
/// Words keep this far from their slice's edge.
const PAD: f32 = 4.0;
/// How long the straight pieces are that make up an arc: too short to see.
const PIECE: f32 = 1.5;

/// Whether this offset from the centre is on the ring's circle, middle included.
pub fn on_ring((dx, dy): (f32, f32)) -> bool {
    dx.hypot(dy) <= SIZE / 2.0
}

/// The slot at this offset from the centre. Slot 0 is centred at the top and
/// the rest follow clockwise.
pub fn slot_at(dx: f32, dy: f32, count: usize) -> Option<usize> {
    let from_centre = dx.hypot(dy);
    if count == 0 || !(HOLE..=SIZE / 2.0).contains(&from_centre) {
        return None;
    }
    // The screen's y grows downwards, so this angle is zero at the top and grows clockwise.
    let turns = dx.atan2(-dy) / TAU;
    Some((turns * count as f32).round().rem_euclid(count as f32) as usize)
}

/// What the pointer may choose on an open ring. A ring shifted to stay on its
/// screen can open with a format under the pointer, and a slip would convert.
/// So nothing counts until the pointer has been in the middle or gone as far.
pub struct Aim {
    count: usize,
    /// Where the pointer was as the ring opened, from the centre.
    from: (f32, f32),
    armed: bool,
}

impl Aim {
    pub fn new(count: usize, from: (f32, f32)) -> Self {
        Self { count, from, armed: false }
    }

    /// The ring shows another number of choices now; what was earned stays.
    pub fn recount(&mut self, count: usize) {
        self.count = count;
    }

    /// The choice at this offset from the centre.
    pub fn slot(&mut self, (dx, dy): (f32, f32)) -> Option<usize> {
        self.armed |= dx.hypot(dy) < HOLE || (dx - self.from.0).hypot(dy - self.from.1) >= HOLE;
        if self.armed { slot_at(dx, dy, self.count) } else { None }
    }
}

/// The middle of slot `i`, as an offset from the centre.
pub fn slot_centre(i: usize, count: usize) -> (f32, f32) {
    let (sin, cos) = (TAU * i as f32 / count.max(1) as f32).sin_cos();
    (LABEL_AT * sin, -LABEL_AT * cos)
}

/// The point `r` from the centre at this angle: zero at the top, clockwise.
fn at(r: f32, angle: f32) -> Vector2 {
    let (sin, cos) = angle.sin_cos();
    Vector2 { x: r * sin, y: -r * cos }
}

/// The outline of slice `i`, around the centre. It is a smaller one with sharp
/// corners, grown by `CORNER` on all sides, which rounds them.
pub fn slice(i: usize, count: usize) -> Vec<Vector2> {
    let mut out = Vec::new();
    let mut arc = |middle: Vector2, r: f32, from: f32, to: f32| {
        let pieces = ((to - from).abs() * r / PIECE).ceil().max(1.0) as usize;
        out.extend((0..=pieces).map(|n| at(r, from + (to - from) * n as f32 / pieces as f32)).map(|v| Vector2 { x: middle.x + v.x, y: middle.y + v.y }));
    };
    let centre = at(0.0, 0.0);
    if count <= 1 {
        // The whole band: out and back along one line at the bottom, unseen.
        arc(centre, OUTER, PI, PI + TAU);
        arc(centre, INNER, PI + TAU, PI);
        return out;
    }
    let half = PI / count as f32;
    let mid = 2.0 * half * i as f32;
    let (far, near, side) = (OUTER - CORNER, INNER + CORNER, GAP / 2.0 + CORNER);
    // How far to each side the corners' middles are, so that the gap is as wide
    // near the hub as at the rim.
    let (wide, slim) = (half - (side / far).asin(), half - (side / near).asin());
    arc(centre, OUTER, mid - wide, mid + wide);
    arc(at(far, mid + wide), CORNER, mid + wide, mid + half + FRAC_PI_2);
    arc(at(near, mid + slim), CORNER, mid + half + FRAC_PI_2, mid + slim + PI);
    arc(centre, INNER, mid + slim, mid - slim);
    arc(at(near, mid - slim), CORNER, mid - slim - PI, mid - half - FRAC_PI_2);
    arc(at(far, mid - wide), CORNER, mid - half - FRAC_PI_2, mid - wide);
    out
}

/// Whether this offset from the centre is inside slice `i`, `PAD` from its edge.
fn inside((dx, dy): (f32, f32), i: usize, count: usize) -> bool {
    let r = dx.hypot(dy);
    if !(INNER + PAD..=OUTER - PAD).contains(&r) {
        return false;
    }
    if count <= 1 {
        return true;
    }
    // Both halves of a slice are alike: how far the nearer edge is, by angle.
    let part = TAU / count as f32;
    let off = (dx.atan2(-dy) - part * i as f32 + PI).rem_euclid(TAU) - PI;
    let (across, along) = (part / 2.0 - off.abs()).sin_cos();
    let (across, along) = (r * across, r * along);
    if along > 0.0 && across < GAP / 2.0 + PAD {
        return false;
    }
    // In a corner, the distance from its middle counts.
    let side = GAP / 2.0 + CORNER;
    let clear = |middle: f32| (across - side).hypot(along - (middle * middle - side * side).sqrt()) <= CORNER - PAD;
    across >= side
        || along <= 0.0
        || if r > OUTER - CORNER {
            clear(OUTER - CORNER)
        } else if r < INNER + CORNER {
            clear(INNER + CORNER)
        } else {
            true
        }
}

/// How wide words may be in slice `i`: `high` tall, centred on its slot, their
/// top at `top` from the slot's centre.
pub fn room(i: usize, count: usize, top: f32, high: f32) -> f32 {
    const STEP: f32 = 0.5;
    const ROWS: usize = 4;
    let (x, y) = slot_centre(i, count);
    let fits = |half: f32| (0..=ROWS).all(|n| [-half, half].iter().all(|dx| inside((x + dx, y + top + high * n as f32 / ROWS as f32), i, count)));
    let steps = (1..).map(|n| n as f32 * STEP).take_while(|half| *half < SIZE / 2.0 && fits(*half)).count();
    2.0 * STEP * steps as f32
}

/// The window's place in pixels: centred on the pointer, but whole on its screen.
pub fn placed(pointer: (i32, i32), size_px: i32, screen: RectI) -> RectI {
    // Not `clamp`, which panics on a screen smaller than the ring.
    let left = (pointer.0 - size_px / 2).min(screen.right - size_px).max(screen.left);
    let top = (pointer.1 - size_px / 2).min(screen.bottom - size_px).max(screen.top);
    RectI { left, top, right: left + size_px, bottom: top + size_px }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_go_clockwise_from_the_top() {
        assert_eq!(slot_at(0.0, -88.0, 4), Some(0));
        assert_eq!(slot_at(88.0, 0.0, 4), Some(1));
        assert_eq!(slot_at(0.0, 88.0, 4), Some(2));
        assert_eq!(slot_at(-88.0, 0.0, 4), Some(3));
        for n in 1..=7 {
            for i in 0..n {
                let (x, y) = slot_centre(i, n);
                assert_eq!(slot_at(x, y, n), Some(i));
            }
        }
    }

    #[test]
    fn the_middle_and_outside_choose_nothing() {
        assert_eq!(slot_at(0.0, 0.0, 4), None);
        assert_eq!(slot_at(0.0, -131.0, 4), None);
        assert_eq!(slot_at(0.0, -88.0, 0), None);
    }

    #[test]
    fn a_ring_shifted_under_the_pointer_chooses_nothing_at_once() {
        // Against a screen edge: the pointer is on the right slot as the ring opens.
        let mut aim = Aim::new(4, (88.0, 0.0));
        assert_eq!(aim.slot((88.0, 0.0)), None);
        assert_eq!(aim.slot((90.0, 2.0)), None);
        // Moved far enough, and what it has earned it keeps.
        assert_eq!(aim.slot((88.0, HOLE)), Some(1));
        assert_eq!(aim.slot((88.0, 0.0)), Some(1));
    }

    #[test]
    fn passing_through_the_middle_is_enough_to_choose() {
        let mut aim = Aim::new(4, (60.0, 0.0));
        assert_eq!(aim.slot((39.0, 0.0)), None);
        assert_eq!(aim.slot((60.0, 0.0)), Some(1));
    }

    /// Whether `p` is inside the outline `pts`.
    fn within(p: (f32, f32), pts: &[Vector2]) -> bool {
        let next = pts.iter().cycle().skip(1);
        pts.iter().zip(next).filter(|(a, b)| (a.y > p.1) != (b.y > p.1) && p.0 < a.x + (p.1 - a.y) * (b.x - a.x) / (b.y - a.y)).count() % 2 == 1
    }

    #[test]
    fn slices_do_not_touch_and_stay_in_the_band() {
        for n in 1..=7 {
            let all: Vec<_> = (0..n).map(|i| slice(i, n)).collect();
            for v in all.iter().flatten() {
                assert!((45.99..=124.01).contains(&v.x.hypot(v.y)), "{n}: {v:?}");
            }
            for i in 0..n {
                assert!(all[i].len() > 20);
                for j in 0..i {
                    let apart = all[i].iter().flat_map(|a| all[j].iter().map(move |b| (a.x - b.x).hypot(a.y - b.y))).fold(f32::MAX, f32::min);
                    assert!(apart >= 4.0, "{n}: {i} and {j} are {apart} apart");
                }
            }
        }
    }

    #[test]
    fn every_slice_holds_its_slots_centre() {
        for n in 1..=7 {
            for i in 0..n {
                assert!(within(slot_centre(i, n), &slice(i, n)), "{i} of {n}");
            }
        }
    }

    #[test]
    fn words_get_the_room_there_is_inside_their_slice() {
        for n in 1..=7 {
            for i in 0..n {
                let shape = slice(i, n);
                let (x, y) = slot_centre(i, n);
                for (top, h) in [(-2.0, 15.0), (-4.0, 30.0)] {
                    let half = room(i, n, top, h) / 2.0;
                    assert!(half > 12.0, "{i} of {n}: {half}");
                    for dy in [top, top + h / 2.0, top + h] {
                        for dx in [-half, 0.0, half] {
                            assert!(within((x + dx, y + dy), &shape), "{i} of {n}: {dx}, {dy}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_release_anywhere_on_the_ring_is_ours_to_take() {
        // The middle cancels: the drop must not fall through to what is below.
        assert!(on_ring((0.0, 0.0)));
        assert!(on_ring((0.0, -88.0)));
        assert!(on_ring((SIZE / 2.0, 0.0)));
        assert!(!on_ring((0.0, -131.0)));
        assert!(!on_ring((100.0, 100.0)));
    }

    #[test]
    fn the_ring_stays_on_its_screen() {
        let screen = RectI { left: -1920, top: 0, right: 0, bottom: 1080 };
        let r = placed((-1915, 1075), 260, screen);
        assert_eq!((r.left, r.top, r.right, r.bottom), (-1920, 820, -1660, 1080));
        let r = placed((-960, 540), 260, screen);
        assert_eq!((r.left, r.top), (-1090, 410));
    }
}
