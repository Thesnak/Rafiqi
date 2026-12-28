//! The built-in pictures of Rafiqi and his house. All frames are drawn at one
//! scale, at which he stands `STANDS` pixels tall; `scripts/make-rafiqi.py`
//! cuts them out of the sheets.

macro_rules! frames {
    ($($name:literal),*) => { [$(include_bytes!(concat!("../../res/rafiqi/", $name, ".png")).as_slice()),*] };
}

/// How many pixels tall he stands in them.
pub const STANDS: u32 = 340;

pub const IDLE: [&[u8]; 1] = frames!("idle_0");
pub const WAVE: [&[u8]; 8] = frames!("wave_0", "wave_1", "wave_2", "wave_3", "wave_4", "wave_5", "wave_6", "wave_7");
pub const TALK: [&[u8]; 8] = frames!("talk_0", "talk_1", "talk_2", "talk_3", "talk_4", "talk_5", "talk_6", "talk_7");
pub const CELEBRATE: [&[u8]; 8] = frames!("celebrate_0", "celebrate_1", "celebrate_2", "celebrate_3", "celebrate_4", "celebrate_5", "celebrate_6", "celebrate_7");
pub const WALK: [&[u8]; 8] = frames!("walk_0", "walk_1", "walk_2", "walk_3", "walk_4", "walk_5", "walk_6", "walk_7");
/// He sits and reads.
pub const READ: [&[u8]; 4] = frames!("read_0", "read_1", "read_2", "read_3");
/// He works at his desk.
pub const DESK: [&[u8]; 4] = frames!("desk_0", "desk_1", "desk_2", "desk_3");

pub const HOUSE: &[u8] = include_bytes!("../../res/rafiqi/house.jpg");
