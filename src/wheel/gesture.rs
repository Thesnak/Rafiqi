//! Spotting a Ctrl drag from what a timer sees: keys, button and pointer.

/// What one tick of the timer saw.
#[derive(Clone, Copy)]
pub struct Look {
    pub ctrl: bool,
    pub button: bool,
    pub escape: bool,
    /// The pointer is over a window of ours. Only asked while `starting`.
    pub ours: bool,
    pub at: (i32, i32),
}

#[derive(Debug, PartialEq)]
pub enum Act {
    Nothing,
    Open((i32, i32)),
    Close,
    /// The timer may end.
    Stop,
}

#[derive(Default)]
pub struct Gesture {
    /// Where the button was first seen down.
    start: Option<(i32, i32)>,
    open: bool,
    escaped: bool,
    /// The drag began on our own window.
    ours: bool,
}

/// How far a drag must go to open the ring, in DIPs: well past a slip of the
/// hand, and late enough that a drag of ours has said so itself.
const OPEN_AFTER: f32 = 10.0;

/// `OPEN_AFTER` in the screen's pixels, never less than Windows' own drag distance.
pub fn opening_distance(drag_px: (i32, i32), scale: f32) -> (i32, i32) {
    let ours = (OPEN_AFTER * scale).round() as i32;
    (drag_px.0.max(ours), drag_px.1.max(ours))
}

impl Gesture {
    /// Whether the next button down is the start of a press.
    pub fn starting(&self) -> bool {
        self.start.is_none()
    }

    /// `drag_px` is how far the pointer may move each side of the start and still count as a click.
    pub fn step(&mut self, look: Look, drag_px: (i32, i32)) -> Act {
        if !look.button {
            self.start = None;
            self.escaped = false;
            return if std::mem::take(&mut self.open) {
                Act::Close
            } else if look.ctrl {
                Act::Nothing
            } else {
                Act::Stop
            };
        }
        if self.start.is_none() {
            self.ours = look.ours;
        }
        let start = *self.start.get_or_insert(look.at);
        if look.escape {
            // Explorer drops the drag on Escape, though the button is still down.
            self.escaped = true;
            return if std::mem::take(&mut self.open) { Act::Close } else { Act::Nothing };
        }
        let moved = (look.at.0 - start.0).abs() > drag_px.0 || (look.at.1 - start.1).abs() > drag_px.1;
        if self.open || self.escaped || self.ours || !look.ctrl || !moved {
            return Act::Nothing;
        }
        self.open = true;
        Act::Open(look.at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRAG: (i32, i32) = (4, 4);

    fn held(x: i32, y: i32) -> Look {
        Look { ctrl: true, button: true, escape: false, ours: false, at: (x, y) }
    }

    fn up(x: i32, y: i32) -> Look {
        Look { button: false, ..held(x, y) }
    }

    fn opened() -> Gesture {
        let mut g = Gesture::default();
        g.step(held(10, 10), DRAG);
        assert_eq!(g.step(held(20, 10), DRAG), Act::Open((20, 10)));
        g
    }

    #[test]
    fn a_click_with_ctrl_opens_nothing() {
        let mut g = Gesture::default();
        assert_eq!(g.step(held(10, 10), DRAG), Act::Nothing);
        assert_eq!(g.step(held(12, 12), DRAG), Act::Nothing);
        assert_eq!(g.step(held(14, 6), DRAG), Act::Nothing);
        assert_eq!(g.step(up(12, 12), DRAG), Act::Nothing);
    }

    #[test]
    fn a_ctrl_drag_opens_once() {
        let mut g = opened();
        assert_eq!(g.step(held(30, 10), DRAG), Act::Nothing);
        assert_eq!(g.step(up(30, 10), DRAG), Act::Close);
    }

    #[test]
    fn ctrl_may_be_let_go_once_it_is_open() {
        let mut g = opened();
        assert_eq!(g.step(Look { ctrl: false, ..held(30, 30) }, DRAG), Act::Nothing);
        assert_eq!(g.step(Look { ctrl: false, ..up(30, 30) }, DRAG), Act::Close);
    }

    #[test]
    fn escape_closes_until_the_button_is_up() {
        let mut g = opened();
        assert_eq!(g.step(Look { escape: true, ..held(20, 10) }, DRAG), Act::Close);
        assert_eq!(g.step(held(40, 40), DRAG), Act::Nothing);
        assert_eq!(g.step(held(60, 60), DRAG), Act::Nothing);
        assert_eq!(g.step(Look { ctrl: false, ..up(60, 60) }, DRAG), Act::Stop);
        g.step(held(10, 10), DRAG);
        assert_eq!(g.step(held(20, 10), DRAG), Act::Open((20, 10)));
    }

    #[test]
    fn a_drag_starts_where_the_button_went_down_even_before_ctrl() {
        let mut g = Gesture::default();
        assert_eq!(g.step(Look { ctrl: false, ..held(10, 10) }, DRAG), Act::Nothing);
        assert_eq!(g.step(held(20, 10), DRAG), Act::Open((20, 10)));
    }

    #[test]
    fn a_drag_that_began_on_our_own_window_opens_nothing() {
        let mut g = Gesture::default();
        assert!(g.starting());
        g.step(Look { ours: true, ..held(10, 10) }, DRAG);
        assert!(!g.starting());
        // Off our window by now, but that is not where it began.
        assert_eq!(g.step(held(60, 60), DRAG), Act::Nothing);
        g.step(up(60, 60), DRAG);
        g.step(held(10, 10), DRAG);
        assert_eq!(g.step(held(20, 10), DRAG), Act::Open((20, 10)));
    }

    #[test]
    fn the_ring_waits_for_more_than_a_slip() {
        assert_eq!(opening_distance((4, 4), 1.0), (10, 10));
        assert_eq!(opening_distance((4, 4), 1.5), (15, 15));
        // Never less than what Windows itself takes for a drag.
        assert_eq!(opening_distance((40, 12), 1.0), (40, 12));
    }

    #[test]
    fn with_nothing_held_the_timer_ends() {
        let mut g = Gesture::default();
        assert_eq!(g.step(Look { ctrl: false, ..up(0, 0) }, DRAG), Act::Stop);
    }
}
