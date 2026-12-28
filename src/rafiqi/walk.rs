//! Where Rafiqi goes on the desktop and what he does there: walking, resting,
//! his house, being picked up, and focus sessions. Pure: the windows are in
//! `desktop.rs`. Lengths are pixels, times milliseconds.

/// He falls this fast when let go in the air, per second squared.
const GRAVITY: f32 = 2400.0;
const MINUTE: u64 = 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Walk,
    Stand,
    /// Sits and reads.
    Read,
    Wave,
    Cheer,
    /// On the way to his door.
    GoHome,
    Home,
    /// In the user's hand.
    Held,
    Fall,
    /// At his desk, in a focus session without a house.
    Work,
}

/// Where he is in his house.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Sofa,
    Kitchen,
    Office,
    Bed,
}

/// What the user chose for him.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ways {
    /// How often he walks on instead of resting, in 100.
    pub activity: u32,
    /// Goes home by himself now and then.
    pub visits_home: bool,
    /// A focus session, and the break after it, in minutes.
    pub focus: u32,
    pub rest: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub left: f32,
    pub right: f32,
    /// Another screen goes on there.
    pub past_left: bool,
    pub past_right: bool,
    /// The door of his house, when he can walk to it; it may be on another
    /// screen.
    pub door: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Session {
    pub working: bool,
    pub ends: u64,
}

#[derive(Clone, Debug)]
pub struct Walker {
    pub x: f32,
    /// How high above the ground.
    pub y: f32,
    fall: f32,
    pub left: bool,
    pub doing: Doing,
    /// When what he does began, and when it is over.
    pub since: u64,
    until: u64,
    next_home: u64,
    /// Told to stay where he is.
    pub still: bool,
    pub session: Option<Session>,
    pub place: Place,
    /// He sleeps at home until then.
    pub asleep: Option<u64>,
    /// He has walked off his screen: to the left, or not.
    pub crossed: Option<bool>,
    pub ways: Ways,
    dice: u64,
}

impl Walker {
    pub fn new(x: f32, now: u64, ways: Ways) -> Walker {
        let mut w = Walker {
            x,
            y: 0.0,
            fall: 0.0,
            left: false,
            doing: Doing::Stand,
            since: now,
            until: 0,
            next_home: 0,
            still: false,
            session: None,
            place: Place::Sofa,
            asleep: None,
            crossed: None,
            ways,
            dice: now | 1,
        };
        w.next_home = now + w.between(5, 10) * MINUTE;
        w.start(Doing::Walk, now, 6000);
        w
    }

    /// A number from `a` up to `b`.
    fn between(&mut self, a: u64, b: u64) -> u64 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 7;
        self.dice ^= self.dice << 17;
        a + self.dice % (b - a).max(1)
    }

    fn start(&mut self, doing: Doing, now: u64, lasts: u64) {
        if self.doing != doing {
            self.since = now;
        }
        self.doing = doing;
        self.until = now + lasts;
    }

    /// What he does next, once he is done with the last thing.
    fn choose(&mut self, now: u64) {
        let dice = self.between(0, 100);
        if self.still {
            let lasts = self.between(8000, 20_000);
            return self.start(if dice < 30 { Doing::Read } else { Doing::Stand }, now, lasts);
        }
        if dice < u64::from(self.ways.activity.min(100)) {
            self.left = self.between(0, 2) == 0;
            let lasts = self.between(3000, 10_000);
            self.start(Doing::Walk, now, lasts);
            return;
        }
        match self.between(0, 100) {
            0..60 => {
                let lasts = self.between(2000, 6000);
                self.start(Doing::Stand, now, lasts);
            }
            60..75 => self.start(Doing::Wave, now, 2000),
            _ => {
                let lasts = self.between(15_000, 40_000);
                self.start(Doing::Read, now, lasts);
            }
        }
    }

    /// Waves or cheers, unless his hands are full.
    pub fn show_off(&mut self, what: Doing, now: u64) {
        self.come_out(now);
        if !matches!(self.doing, Doing::Held | Doing::Fall) {
            self.start(what, now, 2600);
        }
    }

    /// Home, and to bed until `until`.
    pub fn sleep(&mut self, now: u64, until: u64) {
        self.asleep = Some(until);
        self.go_home(now);
    }

    pub fn go_home(&mut self, now: u64) {
        if !matches!(self.doing, Doing::Home | Doing::Held | Doing::Fall) {
            self.start(Doing::GoHome, now, u64::MAX / 2);
        }
    }

    pub fn come_out(&mut self, now: u64) {
        self.asleep = None;
        if self.doing == Doing::Home {
            self.next_home = now + self.between(10, 20) * MINUTE;
            self.choose(now);
        }
    }

    pub fn hold(&mut self, now: u64) {
        self.start(Doing::Held, now, u64::MAX / 2);
    }

    /// Let go, wherever that is.
    pub fn let_go(&mut self, now: u64) {
        self.fall = 0.0;
        self.start(Doing::Fall, now, u64::MAX / 2);
    }

    pub fn focus(&mut self, now: u64) {
        self.session = Some(Session { working: true, ends: now + u64::from(self.ways.focus) * MINUTE });
        self.asleep = None;
        if self.doing == Doing::Home {
            self.place = Place::Office;
        }
    }

    pub fn stop_focus(&mut self, now: u64) {
        self.session = None;
        self.come_out(now);
        if self.doing == Doing::Work {
            self.choose(now);
        }
    }

    /// `ms` later. Says how many minutes are over when a session has ended.
    pub fn step(&mut self, now: u64, ms: u64, ground: Ground, speed: f32) -> Option<u32> {
        let mut over = None;
        if let Some(s) = self.session
            && now >= s.ends
        {
            over = Some(if s.working { self.ways.focus } else { self.ways.rest });
            if s.working {
                self.session = Some(Session { working: false, ends: now + u64::from(self.ways.rest) * MINUTE });
                if matches!(self.doing, Doing::Work | Doing::Home) {
                    self.show_off(Doing::Cheer, now);
                }
            } else {
                self.stop_focus(now);
            }
        }
        let working = self.session.is_some_and(|s| s.working);
        // The house was taken away while he was in it, or on his way.
        if ground.door.is_none() && matches!(self.doing, Doing::Home | Doing::GoHome) {
            self.choose(now);
        }
        if self.asleep.is_some_and(|t| now >= t) {
            self.come_out(now);
        }
        if working && !matches!(self.doing, Doing::Home | Doing::GoHome | Doing::Held | Doing::Fall | Doing::Work) {
            if ground.door.is_some() { self.go_home(now) } else { self.start(Doing::Work, now, u64::MAX / 2) }
        }
        let s = ms.min(100) as f32 / 1000.0;
        match self.doing {
            Doing::Held | Doing::Work => {}
            Doing::Fall => {
                self.fall += GRAVITY * s;
                self.y = (self.y - self.fall * s).max(0.0);
                if self.y == 0.0 {
                    self.start(Doing::Stand, now, 600);
                }
            }
            Doing::GoHome => {
                let door = ground.door.unwrap_or(self.x);
                let far = door - self.x;
                let way = speed * 1.6 * s;
                self.left = far < 0.0;
                if far.abs() <= way {
                    self.x = door;
                    self.place = match self.between(0, 3) {
                        _ if working => Place::Office,
                        _ if self.asleep.is_some() => Place::Bed,
                        0 => Place::Kitchen,
                        1 => Place::Office,
                        _ => Place::Sofa,
                    };
                    let lasts = self.between(40_000, 120_000);
                    self.start(Doing::Home, now, lasts);
                } else {
                    self.x += way.copysign(far);
                }
            }
            Doing::Home => {
                if now >= self.until && !working && self.asleep.is_none() {
                    self.come_out(now);
                }
            }
            Doing::Walk => {
                self.x += if self.left { -speed * s } else { speed * s };
                if now >= self.next_home && ground.door.is_some() && self.ways.visits_home && !self.still {
                    self.go_home(now);
                } else if now >= self.until || self.still {
                    self.choose(now);
                }
            }
            Doing::Stand | Doing::Read | Doing::Wave | Doing::Cheer => {
                if now >= self.until {
                    self.choose(now);
                }
            }
        }
        // At an end he goes on to the next screen, or turns round.
        let goes_on = matches!(self.doing, Doing::Walk | Doing::GoHome);
        if goes_on && ((self.left && ground.past_left && self.x < ground.left) || (!self.left && ground.past_right && self.x > ground.right)) {
            self.crossed = Some(self.left);
        } else if self.doing != Doing::Held {
            if self.x <= ground.left {
                (self.x, self.left) = (ground.left, false);
            } else if self.x >= ground.right {
                (self.x, self.left) = (ground.right, true);
            }
        }
        over
    }

    /// How soon he has to be looked at again: a moving one often, one who
    /// rests hardly.
    pub fn pace(&self) -> u32 {
        match self.doing {
            Doing::Walk | Doing::GoHome | Doing::Fall => 33,
            Doing::Read | Doing::Work => 250,
            Doing::Wave | Doing::Cheer => 60,
            Doing::Stand | Doing::Held => 200,
            Doing::Home => 1000,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GROUND: Ground = Ground { left: 50.0, right: 950.0, past_left: false, past_right: false, door: Some(800.0) };
    const WAYS: Ways = Ways { activity: 55, visits_home: true, focus: 25, rest: 5 };

    /// `ms` of it, in steps of 33.
    fn run(w: &mut Walker, from: u64, ms: u64, ground: Ground) -> (u64, Vec<u32>) {
        let mut over = Vec::new();
        let mut now = from;
        while now < from + ms {
            now += 33;
            over.extend(w.step(now, 33, ground, 80.0));
            assert!(w.doing == Doing::Held || (ground.left..=ground.right).contains(&w.x), "never off the screen: {}", w.x);
        }
        (now, over)
    }

    #[test]
    fn he_walks_about_rests_and_goes_home_now_and_then() {
        let mut w = Walker::new(500.0, 1000, WAYS);
        let mut seen = Vec::new();
        let mut now = 1000;
        for _ in 0..60 * 60 * 30 {
            now += 33;
            w.step(now, 33, GROUND, 80.0);
            assert!((GROUND.left..=GROUND.right).contains(&w.x));
            if !seen.contains(&w.doing) {
                seen.push(w.doing);
            }
        }
        for d in [Doing::Walk, Doing::Stand, Doing::Read, Doing::Wave, Doing::GoHome, Doing::Home] {
            assert!(seen.contains(&d), "{d:?} within an hour");
        }
    }

    #[test]
    fn he_turns_round_at_the_edge() {
        let mut w = Walker::new(949.0, 0, WAYS);
        w.left = false;
        w.step(33, 33, GROUND, 80.0);
        assert!(w.left);
        assert_eq!(w.x, GROUND.right);
    }

    #[test]
    fn let_go_in_the_air_he_falls_to_the_ground() {
        let mut w = Walker::new(500.0, 0, WAYS);
        w.hold(10);
        w.y = 400.0;
        w.step(43, 33, GROUND, 80.0);
        assert_eq!(w.y, 400.0, "held");
        w.let_go(50);
        run(&mut w, 50, 1500, GROUND);
        assert_eq!(w.y, 0.0);
        assert_ne!(w.doing, Doing::Fall);
    }

    #[test]
    fn a_focus_session_keeps_him_home_then_gives_a_break() {
        let mut w = Walker::new(500.0, 0, WAYS);
        w.focus(0);
        let (now, over) = run(&mut w, 0, 10_000, GROUND);
        assert!(over.is_empty());
        assert_eq!(w.doing, Doing::Home);
        let (now, over) = run(&mut w, now, 25 * MINUTE, GROUND);
        assert_eq!(over, [25]);
        assert!(w.session.is_some_and(|s| !s.working));
        let (_, over) = run(&mut w, now, 5 * MINUTE, GROUND);
        assert_eq!(over, [5]);
        assert_eq!(w.session, None);
    }

    #[test]
    fn without_a_house_he_works_where_he_is() {
        let ground = Ground { door: None, ..GROUND };
        let mut w = Walker::new(500.0, 0, WAYS);
        w.focus(0);
        run(&mut w, 0, 1000, ground);
        assert_eq!(w.doing, Doing::Work);
        w.stop_focus(1000);
        assert_ne!(w.doing, Doing::Work);
    }

    #[test]
    fn he_comes_out_when_his_house_is_taken_away() {
        let mut w = Walker::new(800.0, 0, WAYS);
        w.go_home(0);
        run(&mut w, 0, 200, GROUND);
        assert_eq!(w.doing, Doing::Home);
        run(&mut w, 200, 40, Ground { door: None, ..GROUND });
        assert!(!matches!(w.doing, Doing::Home | Doing::GoHome));
    }

    #[test]
    fn told_to_stay_he_doesnt_walk() {
        let mut w = Walker::new(500.0, 0, WAYS);
        w.still = true;
        run(&mut w, 0, 10 * MINUTE, GROUND);
        assert!((w.x - 500.0).abs() < 10.0);
    }

    #[test]
    fn resting_costs_less_than_walking() {
        let mut w = Walker::new(500.0, 0, WAYS);
        let walking = w.pace();
        w.doing = Doing::Home;
        assert!(w.pace() > 10 * walking);
    }

    #[test]
    fn he_walks_on_to_the_next_screen() {
        let ground = Ground { past_right: true, door: None, ..GROUND };
        let mut w = Walker::new(949.0, 0, WAYS);
        w.left = false;
        w.step(33, 33, ground, 80.0);
        assert_eq!(w.crossed, Some(false));
        let mut w = Walker::new(51.0, 0, WAYS);
        w.left = true;
        w.step(33, 33, ground, 80.0);
        assert_eq!((w.crossed, w.left), (None, false), "nothing goes on there");
    }

    #[test]
    fn his_house_can_be_on_the_next_screen() {
        let ground = Ground { past_left: true, door: Some(-300.0), ..GROUND };
        let mut w = Walker::new(60.0, 0, WAYS);
        w.go_home(0);
        for n in 1..60 {
            w.step(n * 33, 33, ground, 80.0);
        }
        assert_eq!(w.crossed, Some(true));
        assert_eq!(w.doing, Doing::GoHome);
    }

    #[test]
    fn he_sleeps_until_it_is_time() {
        let mut w = Walker::new(800.0, 0, WAYS);
        w.sleep(0, 20 * MINUTE);
        let (now, _) = run(&mut w, 0, 19 * MINUTE, GROUND);
        assert_eq!((w.doing, w.place), (Doing::Home, Place::Bed));
        run(&mut w, now, 2 * MINUTE, GROUND);
        assert_eq!(w.asleep, None);
        assert_ne!(w.doing, Doing::Home);
    }

    #[test]
    fn he_works_in_his_office_and_cheers_when_it_is_done() {
        let ways = Ways { focus: 1, rest: 1, ..WAYS };
        let mut w = Walker::new(790.0, 0, ways);
        w.focus(0);
        let (now, _) = run(&mut w, 0, 30_000, GROUND);
        assert_eq!((w.doing, w.place), (Doing::Home, Place::Office));
        let (_, over) = run(&mut w, now, 30_100, GROUND);
        assert_eq!(over, [1]);
        assert_eq!(w.doing, Doing::Cheer);
    }

    #[test]
    fn he_goes_home_by_himself_only_when_he_may() {
        let mut w = Walker::new(500.0, 0, Ways { visits_home: false, ..WAYS });
        let mut now = 0;
        for _ in 0..60 * 30 * 30 {
            now += 33;
            w.step(now, 33, GROUND, 80.0);
            assert!(!matches!(w.doing, Doing::GoHome | Doing::Home));
        }
    }
}
