# Prayer and Azkar Popups Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** The island says when prayers and azkar are due.

**Architecture:** `src/prayer/` holds pure time logic plus one waiting thread that fetches the day's times and sends `AppEvent::Prayer`. The app turns that into a popup.

**Tech Stack:** Rust 2024, `net::Net`, `kept.rs`; no new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-22-prayer-azkar-popups-design.md`

## Global Constraints
- `[prayer]`: `enabled = false`, `city = ""`, `country = ""`, `method = 5`.
- Pre-adhan -10 min, after prayer +15, morning = sunrise +5, evening = Asr +35.
- A popup more than 10 minutes late is not shown; `can_wait` is true.
- Arabic text is written directly, not through `tr`.
- Only city, country and method go to `api.aladhan.com`.

## Review Focus
- Timings with a suffix ("05:17 (EET)"): read as 05:17.
- Missing or broken timing in the answer: the whole answer is refused.
- Offline at a new day: the last saved times are used and the fetch is retried.
- City with spaces or Arabic letters: percent-encoded.
- Setting turned off or changed while waiting: the old thread stops.

### Task 1: Time logic
**Files:** Create `src/prayer/mod.rs`; modify `src/main.rs` (`mod prayer;`).

**Produces:** `enum Kind { Before(Prayer), Adhan(Prayer), After(Prayer), Morning, Evening }`, `enum Prayer { Fajr, Dhuhr, Asr, Maghrib, Isha }`, `struct Times { fajr, sunrise, dhuhr, asr, maghrib, isha: u16 }` (minutes of day), `parse(&Value) -> Option<Times>`, `events(&Times) -> Vec<(u16, Kind)>` (sorted), `due(&[(i64, Kind)], after: i64, now: i64) -> Vec<Kind>`, `text(Kind) -> (&'static str, &'static str)`.

- [ ] Tests: `timings_are_read_with_or_without_a_zone`, `a_broken_answer_is_refused`, `each_prayer_gets_its_three_popups_and_azkar_twice`, `what_is_over_ten_minutes_late_is_skipped`
- [ ] `cargo test prayer` fails, implement, passes

### Task 2: Config, waiting thread, popup
**Files:** Modify `src/config/mod.rs` (`PrayerCfg`, `Config.prayer`), `src/events.rs` (`Prayer(crate::prayer::Kind)`), `src/popups/mod.rs` (`PopupKind::Prayer(Kind)`), `src/app.rs` (`apply_config`, startup, `on_event`), `README.md`.

**Produces:** `prayer::watch(cfg: &PrayerCfg, tx: &EventSender)`: restarts only when the settings change; no thread while disabled. Saves `data\prayer.json`.

- [ ] Tests: `prayer_popups_are_off_until_chosen`, `a_prayer_popup_waits_to_be_seen`, `the_place_is_percent_encoded`
- [ ] `cargo test` passes, `cargo build --release` succeeds
- [ ] README: a row in "What goes online" and the `[prayer]` keys
