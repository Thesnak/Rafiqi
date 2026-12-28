//! What the Settings window shows: pages of rows, each bound to one config
//! key. Pure data plus the small maths the window needs.

use std::ops::Range;

use crate::config::{Backdrop, Rgba, BarApps, BatteryOpens, QuickButton, StartLogo, BarEdge, BarHide, BarMonitors, BarShape, BarSpeed, BarWidth, ClockDate, Config, Dodge, FollowMode, Idle, OpenOn, PANELS, Shape, SortBy, VerticalAlign, with_panel};
use crate::i18n::Lang;
use crate::layout::{OPEN_WIDTH_MIN, SLIM_H_MAX, SLIM_H_MIN};
use crate::panels::PanelId;
use crate::prayer::Kind;
use crate::window::hotkeys::Hotkey;

/// What to say about a tab besides its name.
fn panel_words(id: PanelId) -> &'static str {
    match id {
        PanelId::ScreenTime => k!("Off: nothing is counted. It never leaves your PC."),
        _ => "",
    }
}

const SEARCH_KEYS: &[(&str, &str)] = &[("alt+space", k!("Alt+Space")), ("ctrl+space", k!("Ctrl+Space")), ("off", k!("Off"))];
const VOICE_KEYS: &[(&str, &str)] = &[("ctrl+alt+space", "Ctrl+Alt+Space"), ("ctrl+shift+v", "Ctrl+Shift+V"), ("ctrl+f9", "Ctrl+F9")];
const SHOT_KEYS: &[(&str, &str)] = &[("ctrl+printscreen", k!("Ctrl+Print Screen")), ("ctrl+shift+s", k!("Ctrl+Shift+S")), ("off", k!("Off"))];
const ISLAND_KEYS: &[(&str, &str)] = &[("alt+`", k!("Alt+`")), ("ctrl+shift+space", k!("Ctrl+Shift+Space")), ("off", k!("Off"))];

/// Which of `options` is in use; none when config.toml has other keys.
fn chosen_key(options: &'static [(&'static str, &'static str)], key: Hotkey) -> &'static str {
    options.iter().find(|(v, _)| key.is(v)).map_or("", |(v, _)| v)
}

pub enum Control {
    Toggle { table: &'static str, key: &'static str, get: fn(&Config) -> bool },
    Choice { table: &'static str, key: &'static str, options: &'static [(&'static str, &'static str)], get: fn(&Config) -> &'static str },
    Slider { table: &'static str, key: &'static str, min: f32, max: f32, step: f32, unit: &'static str, get: fn(&Config) -> f32 },
    /// One tab on or off (the top-level `panels` list).
    Panel(&'static str),
    /// Theme cards with colour swatches (top-level `theme`).
    Themes,
    /// Apps whose copies the clipboard skips, as chips; × keeps them again.
    Skipped,
    /// Muted apps as chips; × unmutes.
    Muted,
    /// Data folder path and buttons.
    DataFolder,
    /// Settings, notes, tasks and reminders into a file and back (#154).
    Backup,
    /// The version, whether there is a newer one, and a button.
    Updates,
    /// Calendars followed by their link, and how to add one.
    Calendars,
    /// Whisper's download, and the user's spoken commands.
    VoiceSetup,
    /// The Whisper models there are, to switch between or add.
    VoiceModels,
    /// The spoken commands, each to try or remove.
    VoiceCommands,
    /// Sentences that work.
    VoiceExamples,
    /// One line typed by the user: what it says while empty, and what is set.
    Text { table: &'static str, key: &'static str, hint: &'static str, get: fn(&Config) -> &str },
    /// Buttons that call Rafiqi down to do something, to see what it is like.
    Try(&'static [(&'static str, Kind)]),
    /// His picture, what he does, and a word with him.
    Hero,
    /// Today's prayers, or what is missing to have them.
    PrayerToday,
    /// Cities as chips; one brings its country and way of calculating.
    Cities,
    /// The ways of calculating, as chips.
    Methods,
    /// The adhan's sound file: pick, try, stop, remove.
    AdhanSound,
    /// Prompts for the user's own Rafiqi pictures, and their folder.
    RafiqiLook,
    /// The AI tab's assistants, each shown or hidden; the user's own with × (#27).
    AiAssistants,
    /// Assistants found on this PC, and Paste link.
    AiAdd,
    /// The music player the island follows.
    Player,
    /// The languages as chips (`general.language`).
    Language,
}

pub struct Row {
    pub label: &'static str,
    pub desc: &'static str,
    pub control: Control,
    /// Starts a new card, apart from the rows above.
    pub apart: bool,
    /// The words over that card, if any.
    pub head: &'static str,
    /// When it does anything: it is pale and can't be pressed otherwise.
    pub when: Option<fn(&Config) -> bool>,
}

impl Row {
    /// The same row, at the top of a card of its own.
    fn apart(self) -> Row {
        Row { apart: true, ..self }
    }

    /// The same row, at the top of a card with words over it.
    fn under(self, head: &'static str) -> Row {
        Row { apart: true, head, ..self }
    }

    /// The same row, of use only while `when` is so.
    fn when(self, when: fn(&Config) -> bool) -> Row {
        Row { when: Some(when), ..self }
    }

    pub fn works(&self, cfg: &Config) -> bool {
        self.when.is_none_or(|w| w(cfg))
    }
}

impl Control {
    /// A switch: pressing anywhere on its row flips it.
    pub fn flips(&self) -> bool {
        matches!(self, Control::Toggle { .. } | Control::Panel(_))
    }

    /// Shows more than one line of things, so it has a card to itself.
    pub fn is_block(&self) -> bool {
        matches!(
            self,
            Control::Themes
                | Control::Muted
                | Control::Skipped
                | Control::DataFolder
                | Control::Backup
                | Control::Updates
                | Control::Calendars
                | Control::RafiqiLook
                | Control::AdhanSound
                | Control::Hero
                | Control::PrayerToday
                | Control::Cities
                | Control::Methods
                | Control::VoiceSetup
                | Control::VoiceModels
                | Control::VoiceCommands
                | Control::VoiceExamples
                | Control::Language
                | Control::AiAssistants
                | Control::AiAdd
                | Control::Player
        )
    }
}

pub struct Page {
    pub title: &'static str,
    pub glyph: char,
    /// One line under the page's title.
    pub subtitle: &'static str,
    /// Behind the page's icon in the sidebar.
    pub colour: Rgba,
    pub rows: Vec<Row>,
}

fn row(label: &'static str, desc: &'static str, control: Control) -> Row {
    Row { label, desc, control, apart: false, head: "", when: None }
}

/// Which rows share a card: a block control has one to itself, the tabs
/// switched on and off share one, and a row marked apart starts a new one.
pub fn cards(rows: &[Row]) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        let joins = i > 0 && {
            let prev = &rows[i - 1];
            let tab = |c: &Control| matches!(c, Control::Panel(_));
            !r.apart && !r.control.is_block() && !prev.control.is_block() && tab(&r.control) == tab(&prev.control)
        };
        match out.last_mut() {
            Some(card) if joins => card.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

fn toggle(table: &'static str, key: &'static str, get: fn(&Config) -> bool) -> Control {
    Control::Toggle { table, key, get }
}

#[allow(clippy::too_many_arguments)]
fn slider(table: &'static str, key: &'static str, min: f32, max: f32, step: f32, unit: &'static str, get: fn(&Config) -> f32) -> Control {
    Control::Slider { table, key, min, max, step, unit, get }
}

/// The slider's unit for minutes: said as "5 min", and 0 as "Off".
pub const MINUTES: &str = "minutes";

/// A city to pick: its name here and in Arabic, its country as the prayer
/// service knows it, and that country's way of calculating.
pub struct City(pub &'static str, pub &'static str, pub &'static str, pub u8);

pub const CITIES: [City; 16] = [
    City("Cairo", "القاهرة", "Egypt", 5),
    City("Giza", "الجيزة", "Egypt", 5),
    City("Alexandria", "الإسكندرية", "Egypt", 5),
    City("Mansoura", "المنصورة", "Egypt", 5),
    City("Tanta", "طنطا", "Egypt", 5),
    City("Assiut", "أسيوط", "Egypt", 5),
    City("Luxor", "الأقصر", "Egypt", 5),
    City("Aswan", "أسوان", "Egypt", 5),
    City("Makkah", "مكة المكرمة", "Saudi Arabia", 4),
    City("Madinah", "المدينة المنورة", "Saudi Arabia", 4),
    City("Riyadh", "الرياض", "Saudi Arabia", 4),
    City("Jeddah", "جدة", "Saudi Arabia", 4),
    City("Dubai", "دبي", "United Arab Emirates", 16),
    City("Kuwait City", "الكويت", "Kuwait", 9),
    City("Doha", "الدوحة", "Qatar", 10),
    City("Amman", "عمّان", "Jordan", 23),
];

/// The ways of calculating: Aladhan's number, and whose it is.
pub const METHODS: [(u8, &str, &str); 12] = [
    (5, "Egypt", "الهيئة المصرية"),
    (4, "Umm al-Qura", "أم القرى"),
    (3, "Muslim World League", "رابطة العالم الإسلامي"),
    (8, "Gulf", "الخليج"),
    (16, "Dubai", "دبي"),
    (9, "Kuwait", "الكويت"),
    (10, "Qatar", "قطر"),
    (23, "Jordan", "الأردن"),
    (13, "Turkey", "تركيا"),
    (21, "Morocco", "المغرب"),
    (1, "Karachi", "كراتشي"),
    (2, "North America", "أمريكا الشمالية"),
];

/// A name of a place or a prayer: in Arabic letters for Arabic, else in Latin.
pub fn named(latin: &'static str, arabic: &'static str) -> &'static str {
    if crate::i18n::from_the_right() { arabic } else { latin }
}

/// The pages in the order of the sidebar, in groups with a caption each.
/// Named by their titles.
pub const GROUPS: [(&str, &[&str]); 4] = [
    ("", &["General", "Appearance"]),
    (k!("Companion"), &["Rafiqi", "Prayer times", "Verses and azkar", "Reminders and focus", "Voice commands"]),
    (k!("Island and dock"), &["Behaviour", "Popups", "Tabs", "Taskbar"]),
    (k!("Apps and data"), &["AI", "Music", "Calendar", "Clipboard", "Notifications", "Data & about"]),
];

pub fn pages() -> Vec<Page> {
    let mut all = every_page();
    let mut take = |title: &str| all.iter().position(|p| p.title == title).map(|i| all.remove(i));
    GROUPS.iter().flat_map(|(_, titles)| titles.iter()).filter_map(|t| take(t)).collect()
}

/// He is on the desktop, and so is his house.
fn walks(c: &Config) -> bool {
    c.rafiqi.walks
}

fn has_house(c: &Config) -> bool {
    c.rafiqi.walks && c.rafiqi.house
}

fn prays(c: &Config) -> bool {
    c.prayer.enabled
}

/// The pages about Rafiqi and what he reminds of.
fn companion() -> Vec<Page> {
    vec![
        Page {
            title: k!("Rafiqi"),
            glyph: '\u{E77B}',
            subtitle: k!("Where he walks, how he looks and what he calls you"),
            colour: Rgba(0x3F, 0xB9, 0x84, 0xFF),
            rows: vec![
                row(k!("Rafiqi"), k!("He walks on your desktop and comes down with your prayers and reminders."), Control::Hero),
                row(k!("With prayers and reminders"), k!("He comes down under the island with prayers and reminders"), toggle("rafiqi", "enabled", |c| c.rafiqi.enabled)),
                row(k!("Rafiqi on the desktop"), k!("He walks along the bottom of the screen; right-click him for more"), toggle("rafiqi", "walks", |c| c.rafiqi.walks)).under(k!("On the desktop")),
                row(k!("Rafiqi's size"), "", slider("rafiqi", "size", 50.0, 200.0, 10.0, "%", |c| c.rafiqi.size)).when(walks),
                row(k!("Rafiqi's walking speed"), "", slider("rafiqi", "speed", 30.0, 300.0, 10.0, "%", |c| c.rafiqi.speed)).when(walks),
                row(k!("How much he walks"), "", slider("rafiqi", "activity", 0.0, 100.0, 5.0, "%", |c| c.rafiqi.activity as f32)).when(|c| walks(c) && !c.rafiqi.still),
                row(k!("Stay in one place"), k!("He stands where you put him"), toggle("rafiqi", "still", |c| c.rafiqi.still)).when(walks),
                row(k!("Walk on all screens"), "", toggle("rafiqi", "screens", |c| c.rafiqi.screens)).when(walks),
                row(k!("In front of other windows"), "", toggle("rafiqi", "on_top", |c| c.rafiqi.on_top)).when(walks),
                row(k!("Rafiqi's house"), k!("A small house on the desktop; drag it where you like"), toggle("rafiqi", "house", |c| c.rafiqi.house)).under(k!("His house")).when(walks),
                row(k!("Size of the house"), "", slider("rafiqi", "house_size", 50.0, 250.0, 10.0, "%", |c| c.rafiqi.house_size)).when(has_house),
                row(k!("Go home by himself"), k!("Now and then, and to bed at night"), toggle("rafiqi", "visits_home", |c| c.rafiqi.visits_home)).when(has_house),
                row(k!("Your name"), k!("What he calls you; it stays on this PC"), Control::Text { table: "rafiqi", key: "name", hint: k!("Write your name"), get: |c| &c.rafiqi.name }).under(k!("Greeting")),
                row(k!("Say hello at the start"), k!("Each time he comes to the desktop"), toggle("rafiqi", "greets", |c| c.rafiqi.greets)).when(walks),
                row(k!("Your own pictures"), k!("Copy each prompt, make the picture, and save it in the folder under its name"), Control::RafiqiLook).under(k!("His look")),
            ],
        },
        Page {
            title: k!("Prayer times"),
            glyph: '\u{E708}',
            subtitle: k!("Today's prayers, your city and the adhan"),
            colour: Rgba(0x2F, 0x9E, 0xA6, 0xFF),
            rows: vec![
                row(k!("Prayer times and azkar"), k!("The adhan, ten minutes before it, and azkar after each prayer"), toggle("prayer", "enabled", prays)),
                row(k!("Today"), "", Control::PrayerToday),
                row(k!("Your city"), k!("Press yours; its country and way of calculating come with it"), Control::Cities).under(k!("Where you are")).when(prays),
                row(k!("Another city"), k!("In English, as on a map"), Control::Text { table: "prayer", key: "city", hint: "Cairo", get: |c| &c.prayer.city }).when(prays),
                row(k!("Country"), k!("In English too"), Control::Text { table: "prayer", key: "country", hint: "Egypt", get: |c| &c.prayer.country }).when(prays),
                row(k!("Way of calculating"), k!("The one your country follows"), Control::Methods).when(prays),
                row(k!("Sound of the adhan"), k!("A sound file from your PC, played at each adhan"), Control::AdhanSound).under(k!("The adhan")).when(prays),
                row(k!("Volume"), "", slider("prayer", "adhan_volume", 0.0, 100.0, 5.0, "%", |c| f32::from(c.prayer.adhan_volume))).when(|c| prays(c) && !c.prayer.adhan_sound.is_empty()),
                row(k!("Next prayer on the dock"), k!("Its name and how long is left"), toggle("taskbar", "prayer", |c| c.taskbar.prayer)).apart().when(|c| prays(c) && c.taskbar.enabled),
            ],
        },
        Page {
            title: k!("Verses and azkar"),
            glyph: '\u{E82D}',
            subtitle: k!("A verse or a dhikr now and then, through the day"),
            colour: Rgba(0xC9, 0x9A, 0x3C, 0xFF),
            rows: vec![
                row(k!("Verses and azkar"), k!("One comes down every few minutes"), toggle("dhikr", "enabled", |c| c.dhikr.enabled)),
                row(k!("How often"), "", slider("dhikr", "every_minutes", 5.0, 120.0, 5.0, MINUTES, |c| c.dhikr.every_minutes as f32)).when(|c| c.dhikr.enabled),
                row(k!("See one now"), "", Control::Try(&[(k!("Verse"), Kind::Ayah), (k!("Dhikr"), Kind::Zikr)])),
                row(k!("Azkar with the prayers"), k!("Morning, evening, before sleep and after each prayer; on with the prayer times"), toggle("prayer", "enabled", prays)).apart(),
            ],
        },
        Page {
            title: k!("Reminders and focus"),
            glyph: '\u{E823}',
            subtitle: k!("Water, rest and focus sessions"),
            colour: Rgba(0x5B, 0x8D, 0xEF, 0xFF),
            rows: vec![
                row(k!("Remind me to drink"), "", slider("rafiqi", "water_every", 0.0, 240.0, 10.0, MINUTES, |c| c.rafiqi.water_every as f32)).under(k!("Small reminders")),
                row(k!("Remind me to rest my eyes"), "", slider("rafiqi", "rest_every", 0.0, 240.0, 10.0, MINUTES, |c| c.rafiqi.rest_every as f32)),
                row(k!("See one now"), "", Control::Try(&[(k!("Water"), Kind::Water), (k!("Rest"), Kind::Rest)])),
                row(k!("Focus session"), k!("Right-click Rafiqi on the desktop to start one"), slider("rafiqi", "focus_minutes", 5.0, 120.0, 5.0, MINUTES, |c| c.rafiqi.focus_minutes as f32)).under(k!("Focus sessions")).when(walks),
                row(k!("Break after it"), "", slider("rafiqi", "break_minutes", 1.0, 60.0, 1.0, MINUTES, |c| c.rafiqi.break_minutes as f32)).when(walks),
            ],
        },
    ]
}

fn every_page() -> Vec<Page> {
    let mut all = vec![
        Page {
            title: k!("General"),
            glyph: '\u{E713}',
            subtitle: k!("Startup, updates and where the island shows"),
            colour: Rgba(0x8A, 0x8F, 0x98, 0xFF),
            rows: vec![
                row(k!("Start with Windows"), k!("Open Rafiqi when you sign in"), toggle("general", "start_with_windows", |c| c.general.start_with_windows)),
                row(k!("Look for updates"), k!("On GitHub, every hour; they are installed when you say so"), toggle("general", "updates", |c| c.general.updates)),
                row(
                    k!("Show tray icon"),
                    k!("Without it, right-click the island for Settings and Quit"),
                    toggle("general", "show_tray_icon", |c| c.general.show_tray_icon),
                ),
                row(
                    k!("Screen"),
                    k!("Which monitor shows the island"),
                    Control::Choice {
                        table: "general",
                        key: "follow",
                        options: &[("follow", k!("Follow mouse")), ("primary", k!("Main screen")), ("other", k!("Other screen"))],
                        get: |c| match c.general.follow {
                            FollowMode::Primary => "primary",
                            FollowMode::Other => "other",
                            _ => "follow",
                        },
                    },
                ).apart(),
                row(k!("Hide in fullscreen"), k!("Games and videos get the whole screen"), toggle("island", "hide_in_fullscreen", |c| c.island.hide_in_fullscreen)),
                row(k!("Always show clock in fullscreen"), k!("Keeps the clock pill visible even when a fullscreen app is open"), toggle("island", "fullscreen_clock", |c| c.island.fullscreen_clock)),
                row(
                    k!("Over maximised windows"),
                    k!("Shrink to a thin line so it never covers tabs"),
                    Control::Choice {
                        table: "island",
                        key: "dodge",
                        options: &[("slim", k!("Thin line")), ("off", k!("Keep pill"))],
                        get: |c| if c.island.dodge == Dodge::Slim { "slim" } else { "off" },
                    },
                ),
                row(k!("Keep room for the island"), k!("Maximised and snapped windows stop below it"), toggle("island", "reserve", |c| c.island.reserve)),
                row(k!("Thin line thickness"), k!("How thick the line is over maximised windows"), slider("island", "slim_h", SLIM_H_MIN, SLIM_H_MAX, 1.0, "", |c| c.island.slim_h.clamp(SLIM_H_MIN, SLIM_H_MAX))),
                row(
                    k!("When nothing is playing"),
                    k!("What the closed island shows"),
                    Control::Choice {
                        table: "island",
                        key: "idle",
                        options: &[("clock", k!("Clock")), ("line", k!("Thin line")), ("pill", k!("Empty pill")), ("hidden", k!("Hidden"))],
                        get: |c| match c.island.idle {
                            Idle::Clock => "clock",
                            Idle::Line => "line",
                            Idle::Pill => "pill",
                            Idle::Hidden => "hidden",
                        },
                    },
                ).apart(),
                row(
                    k!("Date on the island's clock"),
                    k!("Shown beside the time; Windows means your short date"),
                    Control::Choice {
                        table: "island",
                        key: "clock_date",
                        options: &[
                            ("none", k!("Off")),
                            ("weekday", k!("Weekday")),
                            ("day", k!("Day and month")),
                            ("short", k!("Windows")),
                            ("iso", "2026-12-31"),
                        ],
                        get: |c| match c.island.clock_date {
                            ClockDate::None => "none",
                            ClockDate::Weekday => "weekday",
                            ClockDate::Day => "day",
                            ClockDate::Short => "short",
                            ClockDate::Iso => "iso",
                        },
                    },
                ),
                row(
                    k!("Thin line while music plays"),
                    k!("The closed island stays a thin line; hover it to see the music"),
                    toggle("island", "music_line", |c| c.island.music_line),
                ),
                row(
                    k!("Song title on the closed island"),
                    k!("Wider while music plays, with the title and artist beside the cover"),
                    toggle("island", "music_title", |c| c.island.music_title),
                ),
                row(k!("Language"), k!("Of the words in the island, the dock and Settings"), Control::Language),
            ],
        },
        Page {
            title: k!("Appearance"),
            glyph: '\u{E790}',
            subtitle: k!("Theme, shape and size of the island"),
            colour: Rgba(0xC9, 0x4F, 0xE0, 0xFF),
            rows: vec![
                row(k!("Theme"), k!("Colours of the island"), Control::Themes),
                row(
                    k!("Windows accent colour"),
                    k!("Themes without an accent of their own use it, and follow when it changes"),
                    toggle("general", "windows_accent", |c| c.general.windows_accent),
                ),
                row(
                    k!("Opacity"),
                    k!("Lower shows more of what is behind the island and the dock"),
                    slider("island", "opacity", crate::config::OPACITY_MIN, 100.0, 5.0, "%", |c| c.active_theme().opacity()),
                ),
                row(k!("Solid when closed"), k!("Windows behind don't show through; music colours still do"), toggle("island", "solid", |c| c.island.solid)),
                row(
                    k!("Shape"),
                    k!("Hanging joins the top edge like a laptop notch"),
                    Control::Choice {
                        table: "island",
                        key: "shape",
                        options: &[("hanging", k!("Hanging")), ("floating", k!("Floating"))],
                        get: |c| if c.island.shape == Shape::Hanging { "hanging" } else { "floating" },
                    },
                ),
                row(k!("Closed width"), "", slider("island", "collapsed_w", 140.0, 320.0, 2.0, "", |c| c.island.collapsed_w)).apart(),
                row(k!("Closed height"), "", slider("island", "collapsed_h", 26.0, 44.0, 1.0, "", |c| c.island.collapsed_h)),
                row(k!("Clock size"), "", slider("island", "clock_size", crate::config::CLOCK_SIZE_MIN, crate::config::CLOCK_SIZE_MAX, 5.0, "%", |c| c.island.clock_size)),
                row(k!("Open width"), "", slider("island", "expanded_w", OPEN_WIDTH_MIN, 800.0, 10.0, "", |c| c.island.expanded_w)),
                row(k!("Open height"), "", slider("island", "expanded_h", 200.0, 400.0, 10.0, "", |c| c.island.expanded_h)),
                row(k!("Closed corners"), "", slider("island", "radius_collapsed", 4.0, 22.0, 1.0, "", |c| c.island.radius_collapsed)).apart(),
                row(k!("Open corners"), "", slider("island", "radius_expanded", 12.0, 40.0, 1.0, "", |c| c.island.radius_expanded)),
                row(k!("Gap from top"), k!("Floating shape only"), slider("island", "top_offset", 0.0, 24.0, 1.0, "", |c| c.island.top_offset)),
            ],
        },
        Page {
            title: k!("Behaviour"),
            glyph: '\u{E916}',
            subtitle: k!("How quickly the island opens and closes"),
            colour: Rgba(0xF5, 0x82, 0x2A, 0xFF),
            rows: vec![
                row(
                    k!("Open island"),
                    k!("Point at the closed island, or click it"),
                    Control::Choice {
                        table: "island",
                        key: "open_on",
                        options: &[("hover", k!("Hover")), ("click", k!("Click"))],
                        get: |c| match c.island.open_on {
                            OpenOn::Hover => "hover",
                            OpenOn::Click => "click",
                        },
                    },
                ),
                row(
                    k!("Open island key"),
                    k!("Opens or closes the island from any app"),
                    Control::Choice {
                        table: "island",
                        key: "key",
                        options: ISLAND_KEYS,
                        get: |c| chosen_key(ISLAND_KEYS, c.island.key),
                    },
                ),
                row(k!("Open after hovering"), k!("How long the pointer rests before it opens"), slider("island", "hover_delay_ms", 0.0, 1000.0, 50.0, " ms", |c| c.island.hover_delay_ms as f32)),
                row(k!("Close after leaving"), "", slider("island", "collapse_delay_ms", 100.0, 1500.0, 50.0, " ms", |c| c.island.collapse_delay_ms as f32)),
                row(k!("Popup time"), k!("How long volume, caps lock… popups stay"), slider("popups", "duration_ms", 800.0, 5000.0, 100.0, " ms", |c| c.popups.duration_ms as f32)),
            ],
        },
        Page {
            title: k!("Popups"),
            glyph: '\u{E7E7}',
            subtitle: k!("What drops down from the island"),
            colour: Rgba(0x7C, 0x5C, 0xF5, 0xFF),
            rows: vec![
                row(k!("Volume"), "", toggle("popups", "volume", |c| c.popups.volume)),
                row(k!("Microphone mute"), "", toggle("popups", "mic", |c| c.popups.mic)),
                row(k!("Caps Lock"), "", toggle("popups", "caps_lock", |c| c.popups.caps_lock)),
                row(k!("Brightness"), "", toggle("popups", "brightness", |c| c.popups.brightness)),
                row(k!("Bluetooth devices"), "", toggle("popups", "bluetooth", |c| c.popups.bluetooth)),
                row(k!("Bluetooth devices disconnecting"), "", toggle("popups", "bluetooth_gone", |c| c.popups.bluetooth_gone)),
                row(k!("Wi-Fi"), k!("When a network connects or disconnects"), toggle("popups", "wifi", |c| c.popups.wifi)),
                row(k!("Notifications"), k!("New notifications drop down from the island"), toggle("popups", "notifications", |c| c.popups.notifications)),
            ],
        },
        Page {
            title: k!("Taskbar"),
            glyph: '\u{E75B}',
            subtitle: k!("Rafiqi's own dock"),
            colour: Rgba(0x2F, 0x7F, 0xEA, 0xFF),
            rows: vec![
                row(
                    k!("Use Rafiqi's taskbar"),
                    k!("Hides Windows' taskbar while on. Right-click the dock for Show Windows taskbar."),
                    toggle("taskbar", "enabled", |c| c.taskbar.enabled),
                ),
                row(
                    k!("Shape"),
                    k!("Hang from the edge like the notch, or float above it"),
                    Control::Choice {
                        table: "taskbar",
                        key: "shape",
                        options: &[("notch", k!("Notch")), ("island", k!("Island"))],
                        get: |c| match c.taskbar.shape {
                            BarShape::Notch => "notch",
                            BarShape::Island => "island",
                        },
                    },
                ).apart(),
                row(
                    k!("Length"),
                    k!("Fitted to its apps, or along the whole edge like Windows' taskbar"),
                    Control::Choice {
                        table: "taskbar",
                        key: "width",
                        options: &[("fit", k!("Fit")), ("full", k!("Full width")), ("maximized", k!("Full over maximised windows"))],
                        get: |c| match c.taskbar.width {
                            BarWidth::Fit => "fit",
                            BarWidth::Full => "full",
                            BarWidth::Maximized => "maximized",
                        },
                    },
                ),
                row(
                    k!("Side"),
                    k!("The dock sits in the middle of this edge"),
                    Control::Choice {
                        table: "taskbar",
                        key: "edge",
                        options: &[("auto", k!("Same as Windows")), ("bottom", k!("Bottom")), ("left", k!("Left")), ("right", k!("Right")), ("top", k!("Top"))],
                        get: |c| match c.taskbar.edge {
                            BarEdge::Auto => "auto",
                            BarEdge::Bottom => "bottom",
                            BarEdge::Left => "left",
                            BarEdge::Right => "right",
                            BarEdge::Top => "top",
                        },
                    },
                ),
                row(
                    k!("Icons on a side dock"),
                    k!("Start at the top and add below, or centred along the side"),
                    Control::Choice {
                        table: "taskbar",
                        key: "vertical_align",
                        options: &[("centre", k!("Centred")), ("top", k!("From the top"))],
                        get: |c| match c.taskbar.vertical_align {
                            VerticalAlign::Top => "top",
                            VerticalAlign::Centre => "centre",
                        },
                    },
                ),
                row(
                    k!("Auto-hide"),
                    k!("Push the pointer against the edge to bring the dock back"),
                    toggle("taskbar", "autohide", |c| c.taskbar.hiding() != BarHide::Off),
                ).apart(),
                row(
                    k!("Hide the dock"),
                    k!("With Auto-hide on"),
                    Control::Choice {
                        table: "taskbar",
                        key: "hide",
                        options: &[("maximized", k!("Over maximised windows")), ("always", k!("Always"))],
                        get: |c| match c.taskbar.hide {
                            BarHide::Always => "always",
                            BarHide::Maximized | BarHide::Off => "maximized",
                        },
                    },
                ),
                row(k!("Windows go under the dock"), k!("With Auto-hide off: maximised windows fill the screen"), toggle("taskbar", "under", |c| c.taskbar.under)),
                row(
                    k!("Screens"),
                    "",
                    Control::Choice {
                        table: "taskbar",
                        key: "monitors",
                        options: &[("all", k!("Every screen")), ("primary", k!("Main screen"))],
                        get: |c| match c.taskbar.monitors {
                            BarMonitors::All => "all",
                            BarMonitors::Primary => "primary",
                        },
                    },
                ).apart(),
                row(
                    k!("Apps on each screen"),
                    k!("With more than one screen"),
                    Control::Choice {
                        table: "taskbar",
                        key: "apps",
                        options: &[("all", k!("All apps")), ("screen", k!("Only that screen's")), ("open", k!("Only open apps"))],
                        get: |c| match c.taskbar.apps {
                            BarApps::All => "all",
                            BarApps::Screen => "screen",
                            BarApps::Open => "open",
                        },
                    },
                ),
                row(
                    k!("Tray icons"),
                    k!("With more than one screen"),
                    Control::Choice {
                        table: "taskbar",
                        key: "tray",
                        options: &[("primary", k!("Main screen")), ("all", k!("Every screen"))],
                        get: |c| match c.taskbar.tray {
                            BarMonitors::Primary => "primary",
                            BarMonitors::All => "all",
                        },
                    },
                ),
                row(k!("Unread badges"), k!("Counts an app's new notifications on its icon"), toggle("taskbar", "badges", |c| c.taskbar.badges)).apart(),
                row(
                    k!("Start button"),
                    k!("The Windows logo in your accent colour, or in Windows' blue"),
                    Control::Choice {
                        table: "taskbar",
                        key: "start_logo",
                        options: &[("accent", k!("Accent colour")), ("windows", k!("Windows blue"))],
                        get: |c| if c.taskbar.start_logo == StartLogo::Windows { "windows" } else { "accent" },
                    },
                ),
                row(k!("Start on the dock"), k!("Off: the Windows key still opens Start"), toggle("taskbar", "start", |c| c.taskbar.start)),
                row(k!("Search on the dock"), k!("Opens Windows' search"), toggle("taskbar", "search", |c| c.taskbar.search)),
                row(k!("Microphone on the dock"), k!("Shows when it's muted or in use; a click opens its settings"), toggle("taskbar", "mic", |c| c.taskbar.mic)),
                row(k!("Network on the dock"), k!("Wi-Fi or cable; a click shows how fast it is"), toggle("taskbar", "network", |c| c.taskbar.network)),
                row(k!("Network speed always shown"), k!("Down and up beside the icon, every second"), toggle("taskbar", "net_speed", |c| c.taskbar.net_speed)),
                row(k!("Sound on the dock"), k!("Its level; a click opens the volume, the wheel over it turns it"), toggle("taskbar", "sound", |c| c.taskbar.sound)),
                row(k!("Keyboard language"), k!("Shown when you have more than one; a click switches"), toggle("taskbar", "language", |c| c.taskbar.language)),
                row(k!("IME mode"), k!("Whether a Chinese, Japanese or Korean keyboard types its own letters or English"), toggle("taskbar", "ime", |c| c.taskbar.ime)),
                row(
                    k!("Battery opens"),
                    k!("Rafiqi's controls on the island, or Windows' quick settings"),
                    Control::Choice {
                        table: "taskbar",
                        key: "battery",
                        options: &[("island", k!("Island")), ("windows", k!("Windows"))],
                        get: |c| if c.taskbar.battery == BatteryOpens::Windows { "windows" } else { "island" },
                    },
                ),
                row(
                    k!("Quick settings button"),
                    k!("Volume, Wi-Fi and more in one click"),
                    Control::Choice {
                        table: "taskbar",
                        key: "quick",
                        options: &[("auto", k!("Desktop PCs only")), ("always", k!("Always")), ("never", k!("Never"))],
                        get: |c| match c.taskbar.quick {
                            QuickButton::Auto => "auto",
                            QuickButton::Always => "always",
                            QuickButton::Never => "never",
                        },
                    },
                ),
                row(k!("Clock on the dock"), k!("The notch already shows the time when nothing is playing"), toggle("taskbar", "clock", |c| c.taskbar.clock)),
                row(k!("CPU on the dock"), k!("Processor and memory in use, every two seconds"), toggle("taskbar", "cpu", |c| c.taskbar.cpu)),
                row(k!("Next prayer on the dock"), k!("Its name and how long is left"), toggle("taskbar", "prayer", |c| c.taskbar.prayer)),
                row(k!("Timer on the dock"), k!("What is left of the Widgets tab's timer"), toggle("taskbar", "timer", |c| c.taskbar.timer)),
                row(k!("Volume with the wheel"), k!("Scroll over the dock to turn the volume"), toggle("taskbar", "wheel_volume", |c| c.taskbar.wheel_volume)),
                row(k!("Show desktop"), k!("A thin strip at the end of the dock"), toggle("taskbar", "desktop", |c| c.taskbar.desktop)),
                row(k!("Line on Show desktop"), k!("Without it, the strip lights up only under the pointer"), toggle("taskbar", "desktop_line", |c| c.taskbar.desktop && c.taskbar.desktop_line)),
                row(k!("Icon zoom"), k!("Icons grow under the pointer"), toggle("taskbar", "zoom", |c| c.taskbar.zoom)).apart(),
                row(
                    k!("Animation speed"),
                    k!("How fast the dock moves"),
                    Control::Choice {
                        table: "taskbar",
                        key: "speed",
                        options: &[("calm", k!("Calm")), ("normal", k!("Normal")), ("quick", k!("Quick"))],
                        get: |c| match c.taskbar.speed {
                            BarSpeed::Calm => "calm",
                            BarSpeed::Normal => "normal",
                            BarSpeed::Quick => "quick",
                        },
                    },
                ),
                row(k!("Size"), k!("How thick the dock is"), slider("taskbar", "height", 32.0, 72.0, 2.0, "", |c| c.taskbar.height_dip())),
                row(k!("Icon size"), k!("How large the app icons are"), slider("taskbar", "icons", 100.0, 150.0, 10.0, "%", |c| c.taskbar.icons.clamp(100.0, 150.0))),
                row(k!("Gap from edge"), k!("Space between an island dock and the screen edge"), slider("taskbar", "gap", 0.0, 24.0, 1.0, "", |c| c.taskbar.gap.clamp(0.0, 24.0))),
            ],
        },
        Page {
            title: k!("Tabs"),
            glyph: '\u{E8A9}',
            subtitle: k!("Which tabs the open island has, and their keys"),
            colour: Rgba(0x13, 0xAF, 0xA8, 0xFF),
            rows: PANELS
                .iter()
                .filter_map(|name| PanelId::from_config_name(name).map(|id| row(id.title(), panel_words(id), Control::Panel(name))))
                .chain([
                    row(
                        k!("Search key"),
                        k!("Opens the Search tab from any app"),
                        Control::Choice {
                            table: "search",
                            key: "key",
                            options: SEARCH_KEYS,
                            get: |c| chosen_key(SEARCH_KEYS, c.search.key),
                        },
                    ).apart(),
                    row(
                        k!("Screenshot key"),
                        k!("Pick an area or a window, from any app"),
                        Control::Choice {
                            table: "screenshots",
                            key: "key",
                            options: SHOT_KEYS,
                            get: |c| chosen_key(SHOT_KEYS, c.screenshots.key),
                        },
                    ),
                    row(k!("Copy screenshots"), k!("Ready to paste; each one is saved in your Screenshots folder too"), toggle("screenshots", "copy", |c| c.screenshots.copy)),
                    row(k!("Preview files with Space"), k!("In Explorer and on the desktop; arrow keys go on, Space or Esc closes"), toggle("preview", "enabled", |c| c.preview.enabled)).apart(),
                    row(k!("Convert with Ctrl+drag"), k!("Drop files on a format; Tab shows tools: ZIP, smaller pictures, GIF"), toggle("tools", "drag_wheel", |c| c.tools.drag_wheel)),
                    row(k!("New wallpaper every day"), k!("From the section you switch \"Daily\" on for in the Wallpapers tab"), toggle("wallpapers", "daily", |c| c.wallpapers.daily)),
                    row(
                        k!("Temperature"),
                        k!("For the weather in the Widgets tab"),
                        Control::Choice {
                            table: "widgets",
                            key: "units",
                            options: &[("auto", k!("Auto")), ("celsius", "°C"), ("fahrenheit", "°F")],
                            get: |c| c.widgets.units.name(),
                        },
                    ),
                    row(k!("Task Manager rows"), k!("Apps listed in the Task Manager tab"), slider("taskmgr", "rows", 4.0, 12.0, 1.0, "", |c| c.taskmgr.rows as f32)).apart(),
                    row(
                        k!("Task Manager order"),
                        "",
                        Control::Choice {
                            table: "taskmgr",
                            key: "sort",
                            options: &[("cpu", k!("CPU")), ("memory", k!("Memory"))],
                            get: |c| if c.taskmgr.sort == SortBy::Memory { "memory" } else { "cpu" },
                        },
                    ),
                ])
                .collect(),
        },
        Page {
            title: k!("AI"),
            glyph: '\u{E99A}',
            subtitle: k!("Which assistants the AI tab shows"),
            colour: Rgba(0x6E, 0x5B, 0xF0, 0xFF),
            rows: vec![
                row(k!("Assistants"), k!("Click one to show or hide it in the AI tab"), Control::AiAssistants),
                row(k!("Add your own"), k!("AI apps on this PC, a website, or any program"), Control::AiAdd),
            ],
        },
        Page {
            title: k!("Music"),
            glyph: '\u{E8D6}',
            subtitle: k!("Lyrics and colours while something plays"),
            colour: Rgba(0xF0, 0x48, 0x7F, 0xFF),
            rows: vec![
                row(
                    k!("Synced lyrics"),
                    k!("Fetched from LRCLIB using only the song title and artist"),
                    toggle("music", "lyrics", |c| c.music.lyrics),
                ),
                row(
                    k!("Lyrics on closed island"),
                    k!("Show the current line on the closed island while playing"),
                    toggle("music", "closed_lyrics", |c| c.music.closed_lyrics),
                ),
                row(k!("Island in the music's colour"), k!("While something plays"), toggle("music", "tint", |c| c.music.tint)),
                row(k!("Clock while music plays"), k!("On the closed island, between the cover and the bars"), toggle("music", "clock", |c| c.music.clock)),
                row(k!("Only icons on the buttons"), k!("Under the record: the apps' icons, without their names"), toggle("music", "icons_only", |c| c.music.icons_only)),
                row(k!("Player to follow"), k!("When several apps have music, the island shows this one"), Control::Player),
            ],
        },
        Page {
            title: k!("Calendar"),
            glyph: '\u{E787}',
            subtitle: k!("Events from the calendars you use"),
            colour: Rgba(0xE8, 0x45, 0x45, 0xFF),
            rows: vec![
                row(k!("Your calendars"), k!("Google Calendar, Outlook or Todoist, by their secret link"), Control::Calendars),
                row(k!("A note before events"), k!("On the island, 10 minutes before each one starts"), toggle("calendar", "notes", |c| c.calendar.notes)),
            ],
        },
        Page {
            title: k!("Clipboard"),
            glyph: '\u{E77F}',
            subtitle: k!("What you copy, kept for later"),
            colour: Rgba(0xE3, 0x9D, 0x12, 0xFF),
            rows: vec![
                row(k!("Clipboard history"), k!("Keep what you copy"), toggle("clipboard", "enabled", |c| c.clipboard.enabled)),
                row(k!("Paste on click"), k!("Clicking an item also pastes it where you were typing"), toggle("clipboard", "paste_on_click", |c| c.clipboard.paste_on_click)),
                row(k!("Keep password copies"), k!("Hidden on screen and encrypted for your Windows account"), toggle("clipboard", "capture_private", |c| c.clipboard.capture_private)),
                row(k!("Items to keep"), k!("Pinned items are always kept"), slider("clipboard", "max_items", 20.0, 500.0, 10.0, "", |c| c.clipboard.max_items as f32)),
                row(k!("Apps not kept"), k!("Their copies stay out of the history"), Control::Skipped),
            ],
        },
        Page {
            title: k!("Notifications"),
            glyph: '\u{EA8F}',
            subtitle: k!("Windows notifications in the island"),
            colour: Rgba(0x2E, 0xAD, 0x5B, 0xFF),
            rows: vec![
                row(k!("Show notifications"), k!("Mirror Windows notifications in the island"), toggle("notifications", "enabled", |c| c.notifications.enabled)),
                row(
                    k!("Pop up when Windows' banners are off"),
                    k!("Turn off an app's banners in Windows to see it only here"),
                    toggle("notifications", "without_banners", |c| c.notifications.without_banners),
                ),
                row(k!("Muted apps"), k!("These never pop up"), Control::Muted),
            ],
        },
        Page {
            title: k!("Voice commands"),
            glyph: '\u{E720}',
            subtitle: k!("Press the key and speak. All on this PC, offline"),
            colour: Rgba(0x1F, 0xA8, 0x8A, 0xFF),
            rows: vec![
                row(k!("Use voice commands"), k!("The microphone is on only after you press the key"), toggle("voice", "enabled", |c| c.voice.enabled)),
                row(k!("Voice key"), "", Control::Choice { table: "voice", key: "key", options: VOICE_KEYS, get: |c| chosen_key(VOICE_KEYS, c.voice.key) }),
                row(
                    k!("How listening ends"),
                    k!("With a second press, when you let go of the key, or by itself"),
                    Control::Choice {
                        table: "voice",
                        key: "mode",
                        options: &[("manual", k!("Second press")), ("hold", k!("Hold the key")), ("auto", k!("Automatic"))],
                        get: |c| match c.voice.mode.as_str() {
                            "hold" => "hold",
                            "auto" => "auto",
                            _ => "manual",
                        },
                    },
                ),
                row(k!("Status and test"), "", Control::VoiceSetup),
                row(k!("Models"), "", Control::VoiceModels).apart(),
                row(
                    k!("Listening quality"),
                    k!("Accurate hears better and takes much longer"),
                    Control::Choice { table: "voice", key: "quality", options: &[("fast", k!("Fast")), ("accurate", k!("Accurate"))], get: |c| if c.voice.quality == "accurate" { "accurate" } else { "fast" } },
                ),
                row(
                    k!("Speech language"),
                    k!("The built-in commands know Arabic and English"),
                    Control::Choice {
                        table: "voice",
                        key: "language",
                        options: &[("ar", "العربية"), ("en", "English"), ("auto", k!("Automatic"))],
                        get: |c| match c.voice.language.as_str() {
                            "en" => "en",
                            "auto" => "auto",
                            _ => "ar",
                        },
                    },
                ),
                row(
                    k!("How exact you must be"),
                    k!("Loose forgives more slips, but may do the wrong thing"),
                    Control::Choice {
                        table: "voice",
                        key: "strictness",
                        options: &[("strict", k!("Strict")), ("normal", k!("Normal")), ("loose", k!("Loose"))],
                        get: |c| match c.voice.strictness.as_str() {
                            "strict" => "strict",
                            "loose" => "loose",
                            _ => "normal",
                        },
                    },
                ),
                row(k!("Sound when listening"), k!("As it starts and as it ends"), toggle("voice", "beep", |c| c.voice.beep)).apart(),
                row(k!("Microphone sensitivity"), k!("Raise it if you aren't heard"), slider("voice", "sensitivity", 5.0, 100.0, 5.0, "%", |c| f32::from(c.voice.sensitivity))),
                row(k!("Silence that ends a sentence"), "", slider("voice", "silence_ms", 500.0, 3000.0, 100.0, " ms", |c| c.voice.silence_ms as f32)),
                row(k!("Longest sentence"), k!("In seconds"), slider("voice", "seconds", 3.0, 60.0, 1.0, "", |c| c.voice.seconds as f32)),
                row(k!("Your commands"), "", Control::VoiceCommands),
                row(k!("You can say"), "", Control::VoiceExamples),
            ],
        },
        Page { title: k!("Data & about"), glyph: '\u{E946}', subtitle: k!("Where things are kept, and the version"), colour: Rgba(0xA0, 0x71, 0x4F, 0xFF), rows: vec![row(k!("Data folder"), k!("Settings and clipboard history live here"), Control::DataFolder), row(k!("Backup"), k!("Settings, notes, tasks and reminders in one file"), Control::Backup), row(k!("Updates"), "", Control::Updates)] },
    ];
    all.extend(companion());
    all
}

/// The `panels` list after switching `name` on or off; switched-on tabs go
/// back to their usual place relative to the others.
pub fn toggle_panel(current: &[String], name: &str, on: bool) -> Vec<String> {
    if on { with_panel(current, name) } else { current.iter().filter(|p| p.as_str() != name).cloned().collect() }
}

/// The slider value under `frac` (0..=1 along the track), snapped to `step`.
pub fn slider_value(frac: f32, min: f32, max: f32, step: f32) -> f32 {
    let v = min + frac.clamp(0.0, 1.0) * (max - min);
    ((v - min) / step).round() * step + min
}

/// A slider value as TOML: whole numbers without a decimal point where the
/// config field is an integer.
pub fn slider_toml(v: f32, step: f32) -> String {
    if step >= 1.0 && v.fract() == 0.0 { format!("{}", v as i64) } else { format!("{v:.1}") }
}

/// The choices of `general.language`: its value and what the chip says,
/// following Windows first. Each language's name is in its own words.
pub fn languages() -> Vec<(&'static str, &'static str)> {
    std::iter::once((crate::i18n::SYSTEM, k!("Same as Windows"))).chain(Lang::ALL.into_iter().map(|l| (l.code(), l.native_name()))).collect()
}

/// Which of `languages` is chosen: an unknown value follows Windows.
pub fn chosen_language(value: &str) -> &'static str {
    Lang::from_code(value).map_or(crate::i18n::SYSTEM, Lang::code)
}

/// What a switch turned `on` needs on too: the line is on the Show desktop strip.
pub fn needs(table: &str, key: &str, on: bool) -> Option<&'static str> {
    (on && (table, key) == ("taskbar", "desktop_line")).then_some("desktop")
}

/// Is this theme a glass (see-through) one, for its preview card.
pub fn is_glass(b: Backdrop) -> bool {
    b == Backdrop::Glass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::edit::{set_value, toml_string};

    #[test]
    fn every_row_writes_a_key_the_config_accepts() {
        let c = Config::default();
        for page in pages() {
            for r in page.rows {
                let (table, key, value) = match r.control {
                    Control::Toggle { table, key, get } => (table, key, get(&c).to_string()),
                    Control::Choice { table, key, get, .. } => (table, key, toml_string(get(&c))),
                    Control::Slider { table, key, step, get, .. } => (table, key, slider_toml(get(&c), step)),
                    _ => continue,
                };
                let text = set_value("", table, key, &value);
                let parsed = crate::config::parse(&text);
                assert!(parsed.is_ok(), "{table}.{key} = {value}: {:?}", parsed.err());
                // Until it is moved, the opacity shown is the theme's own.
                if key == "opacity" {
                    assert_eq!(parsed.unwrap().active_theme().tint, c.active_theme().tint);
                    continue;
                }
                // Off while Show desktop is, whatever it is set to.
                if key == "desktop_line" {
                    continue;
                }
                assert_eq!(parsed.unwrap(), c, "{table}.{key} default must round-trip");
            }
        }
    }

    #[test]
    fn the_line_brings_the_show_desktop_strip_with_it() {
        let line = pages().into_iter().flat_map(|p| p.rows).find_map(|r| match r.control {
            Control::Toggle { key: "desktop_line", get, .. } => Some(get),
            _ => None,
        });
        let line = line.expect("its row");
        let mut c = Config::default();
        assert!(!c.taskbar.desktop && !line(&c), "no strip, no line");
        c.taskbar.desktop = true;
        assert!(line(&c));
        assert_eq!(needs("taskbar", "desktop_line", true), Some("desktop"));
        assert_eq!((needs("taskbar", "desktop_line", false), needs("taskbar", "clock", true)), (None, None));
    }

    #[test]
    fn taskbar_page_edits_the_taskbar_section() {
        let page = pages().into_iter().find(|p| p.title == "Taskbar").expect("Taskbar page");
        let keys: Vec<&str> = page
            .rows
            .iter()
            .filter_map(|r| match r.control {
                Control::Toggle { table: "taskbar", key, .. }
                | Control::Choice { table: "taskbar", key, .. }
                | Control::Slider { table: "taskbar", key, .. } => Some(key),
                _ => None,
            })
            .collect();
        assert_eq!(
            keys,
            ["enabled", "shape", "width", "edge", "vertical_align", "autohide", "hide", "under", "monitors", "apps", "tray", "badges", "start_logo", "start", "search", "mic", "network", "net_speed", "sound", "language", "ime", "battery", "quick", "clock", "cpu", "prayer", "timer", "wheel_volume", "desktop", "desktop_line", "zoom", "speed", "height", "icons", "gap"]
        );
    }

    #[test]
    fn choice_options_are_valid_values() {
        for page in pages() {
            for r in page.rows {
                if let Control::Choice { table, key, options, .. } = r.control {
                    for (v, _) in options {
                        assert!(crate::config::parse(&set_value("", table, key, &toml_string(v))).is_ok(), "{table}.{key} = {v}");
                    }
                }
            }
        }
    }

    #[test]
    fn panels_switch_back_on_in_their_usual_place() {
        let cur = ["music", "clipboard"].map(String::from);
        assert_eq!(toggle_panel(&cur, "taskmgr", true), ["music", "taskmgr", "clipboard"]);
        assert_eq!(toggle_panel(&cur, "music", false), ["clipboard"]);
        assert_eq!(toggle_panel(&cur, "music", true), ["music", "clipboard"]);
    }

    #[test]
    fn every_page_is_in_the_sidebar_once() {
        let titles: Vec<&str> = pages().iter().map(|p| p.title).collect();
        assert_eq!(titles.len(), every_page().len(), "a page is missing in GROUPS");
        assert_eq!(titles, GROUPS.iter().flat_map(|(_, t)| t.iter().copied()).collect::<Vec<_>>());
    }

    #[test]
    fn a_city_brings_a_way_of_calculating_that_is_offered() {
        for City(name, _, country, method) in CITIES {
            assert!(METHODS.iter().any(|m| m.0 == method), "{name}");
            assert!(!country.is_empty() && name.is_ascii() && country.is_ascii(), "{name}: as the service knows it");
        }
        assert!(METHODS.iter().any(|m| m.0 == Config::default().prayer.method));
    }

    fn cards_of(title: &str) -> Vec<std::ops::Range<usize>> {
        cards(&pages().into_iter().find(|p| p.title == title).expect("page").rows)
    }

    #[test]
    fn rows_are_grouped_into_cards() {
        assert_eq!(cards_of("General"), [0..3, 3..9, 9..13, 13..14]);
        // The theme cards stand alone; sizes and corners each have their own card.
        assert_eq!(cards_of("Appearance"), [0..1, 1..5, 5..10, 10..13]);
        let behaviour = cards_of("Behaviour");
        assert_eq!((behaviour.len(), behaviour[0].clone()), (1, 0..5));
        assert_eq!(cards_of("Data & about"), [0..1, 1..2, 2..3]);
        let tabs = cards_of("Tabs");
        assert_eq!(tabs[0], 0..PANELS.len(), "tabs on and off share the first card");
    }

    #[test]
    fn every_row_is_in_exactly_one_card() {
        for page in pages() {
            let all: Vec<usize> = cards(&page.rows).into_iter().flatten().collect();
            assert_eq!(all, (0..page.rows.len()).collect::<Vec<_>>(), "{}", page.title);
        }
    }

    #[test]
    fn each_page_has_its_own_colour_and_a_subtitle() {
        let all = pages();
        for (i, a) in all.iter().enumerate() {
            assert!(!a.subtitle.is_empty(), "{}", a.title);
            assert_eq!(a.colour.3, 0xFF, "{}", a.title);
            for b in &all[i + 1..] {
                assert_ne!(a.colour, b.colour, "{} and {}", a.title, b.title);
            }
        }
    }

    #[test]
    fn every_language_is_offered_after_following_windows() {
        let all = languages();
        assert_eq!(all.len(), 14);
        assert!(all.iter().any(|&(v, name)| v == "ar" && name == "العربية"));
        assert_eq!(all[0], ("system", "Same as Windows"));
        assert!(all.iter().any(|&(v, name)| v == "zh-CN" && name == "简体中文"));
        for (v, _) in &all {
            let text = set_value("", "general", "language", &toml_string(v));
            assert_eq!(crate::config::parse(&text).expect("language parses").general.language, *v);
            assert_eq!(chosen_language(v), *v);
        }
        assert_eq!(chosen_language("tlh"), "system");
        assert_eq!(chosen_language("PT-br"), "pt-BR");
    }

    #[test]
    fn slider_snaps_to_its_step() {
        assert_eq!(slider_value(0.0, 0.0, 1000.0, 50.0), 0.0);
        assert_eq!(slider_value(0.26, 0.0, 1000.0, 50.0), 250.0);
        assert_eq!(slider_value(2.0, 4.0, 12.0, 1.0), 12.0);
        assert_eq!(slider_toml(250.0, 50.0), "250");
    }
}
