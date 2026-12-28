# Drag Wheel Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ctrl-drag files anywhere, drop them on a format in a ring at the pointer, and they are converted.

**Architecture:** A keyboard hook notices Ctrl; a timer that runs only while it is held spots a drag and opens a blank window with an OLE drop target around the pointer. A real file drag reaching it draws the ring; a drop sends files and format to the Tools panel, which converts as it does today.

**Tech Stack:** Rust 2024, `windows` 0.101 (OLE drag and drop, Composition, Direct2D). No new crates or features.

**Spec:** `docs/superpowers/specs/2026-12-25-drag-wheel-design.md`

## Global Constraints

- A dropped file is never moved (`DROPEFFECT_COPY` or `LINK` only); originals are only read; nothing is overwritten.
- The switch is `[tools] drag_wheel`, off by default. Off: no hook, no timer, no window.
- No mouse hook. No code copied from Filee.
- No Tools tab, no wheel.
- Every user-visible word goes through `tr`/`k!` and into all 13 language files, then `NP_WRITE_KEYS=1 cargo test keys_txt`.
- Keep each file's line endings (CRLF or LF). Comments say why, in plain English.
- The work is on the current branch `rafiqi-features`. Commit only if the owner has said to; otherwise skip the commit steps.

## Review Focus

1. Ctrl-drag of a selection box, text or a window: nothing appears, and the click or drag underneath is not disturbed. (Task 1 live check, Task 3 test)
2. Ctrl held for shortcuts, or Ctrl+click to select several files: no window opens before the pointer has moved past the drag distance. (Task 3)
3. Pointer at a screen edge, or on a second screen with another scale: the ring is whole and on that screen. (Task 2)
4. Files of which none can be converted, or a document with no Office: no ring, and the drag goes on as usual. (Task 4)
5. A drop while a job runs: the running job is kept and a popup says to wait. (Task 5)

---

### Task 1: Prove that a blank window receives the drag

Everything else rests on this. If it fails, stop and go back to the owner.

**Files:**
- Create: `src/wheel/mod.rs` (`//!` header, the test only for now)
- Modify: `src/main.rs` (`mod wheel;`)

- [ ] **Step 1: Write `#[ignore]` test `live_a_blank_window_takes_a_drag`**: `OleInitialize`; wait 5 s for the tester to start dragging a file; make a `WS_POPUP` window, 300×300 px around the pointer, ex-style `WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP`; `RegisterDragDrop` a target that prints `entered` in `DragEnter`; pump messages for 10 s; `RevokeDragDrop`, destroy.
- [ ] **Step 2: Run** `cargo test live_a_blank_window -- --ignored --nocapture`, dragging a file from Explorer. Expected: `entered`.
- [ ] **Step 3: Run it again** while dragging a selection box in Explorer. Expected: no `entered`, and the box keeps working.
- [ ] **Step 4: Commit** `test: a blank window takes a file drag`

### Task 2: The ring's geometry

**Files:**
- Create: `src/wheel/layout.rs`

**Interfaces (Produces, all DIPs unless said):**
- `pub const SIZE: f32 = 260.0; pub const HOLE: f32 = 40.0; pub const LABEL_AT: f32 = 88.0;`
- `pub fn slot_at(dx: f32, dy: f32, count: usize) -> Option<usize>`: offsets from the centre; `None` inside `HOLE`, outside `SIZE / 2`, or `count == 0`. Slot 0 is centred at the top, then clockwise, all equal.
- `pub fn slot_centre(i: usize, count: usize) -> (f32, f32)`: offset at `LABEL_AT`.
- `pub fn placed(pointer: (i32, i32), size_px: i32, screen: RectI) -> RectI`: centred on the pointer, moved inside `screen`.

- [ ] **Step 1: Write failing tests**

```rust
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
fn the_ring_stays_on_its_screen() {
    let screen = RectI { left: -1920, top: 0, right: 0, bottom: 1080 };
    let r = placed((-1915, 1075), 260, screen);
    assert_eq!((r.left, r.top, r.right, r.bottom), (-1920, 820, -1660, 1080));
    let r = placed((-960, 540), 260, screen);
    assert_eq!((r.left, r.top), (-1090, 410));
}
```

- [ ] **Step 2: Run** `cargo test wheel::layout`. Expected: fails to compile.
- [ ] **Step 3: Implement.** Check `RectI`'s fields in `layout.rs` first.
- [ ] **Step 4: Run** `cargo test wheel::layout`. Expected: PASS.
- [ ] **Step 5: Commit** `feat: the drag wheel's geometry`

### Task 3: Spotting the drag

**Files:**
- Create: `src/wheel/gesture.rs`

**Interfaces:**
- `pub struct Look { pub ctrl: bool, pub button: bool, pub escape: bool, pub at: (i32, i32) }`
- `pub enum Act { Nothing, Open((i32, i32)), Close, Stop }` (`Stop`: the timer may end)
- `#[derive(Default)] pub struct Gesture`, `pub fn step(&mut self, look: Look, drag_px: (i32, i32)) -> Act`

Rules: the start is where the button was first seen down. `Open` once, when the pointer has left `drag_px` around the start with button and Ctrl down. Once open, releasing Ctrl keeps it; button up or Escape gives `Close`, and after Escape nothing opens until the button was up. `Stop` when Ctrl and button are both up and nothing is open.

- [ ] **Step 1: Write failing tests** with `drag_px = (4, 4)`:
  - `a_click_with_ctrl_opens_nothing`: down at (10,10), still (12,12) → `Nothing`; button up → `Nothing`.
  - `a_ctrl_drag_opens_once`: down at (10,10), then (20,10) → `Open((20, 10))`; (30,10) → `Nothing`; button up → `Close`.
  - `ctrl_may_be_let_go_once_it_is_open`: after `Open`, `ctrl: false, button: true` → `Nothing`.
  - `escape_closes_until_the_button_is_up`: after `Open`, `escape: true` → `Close`; further moves → `Nothing`.
  - `with_nothing_held_the_timer_ends`: all false → `Stop`.
- [ ] **Step 2: Run** `cargo test wheel::gesture`. Expected: fails to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test wheel::gesture`. Expected: PASS.
- [ ] **Step 5: Commit** `feat: spot a Ctrl drag`

### Task 4: The ring's window and drop target

**Files:**
- Create: `src/wheel/window.rs`
- Modify: `src/tools/mod.rs` (`News::Convert`), `src/app.rs` (the `match` in `on_tool`: nothing to do for it)

**Interfaces:**
- Consumes: Task 2; `convert::{together, offers, To}`, `documents::engine(kind)`, `dropped_files` (`taskbar/drop.rs`), `dragout::running()`.
- Produces: `News::Convert { files: Vec<String>, to: convert::To }`
- Produces: `pub fn offered(files: &[String]) -> Option<(Vec<String>, Vec<To>)>`
- Produces: `pub struct Wheel`, `Wheel::open(dev: &RenderDevice, cache: &TextCache, theme: &Theme, pointer: (i32, i32), mon: &MonitorInfo, tx: EventSender) -> Result<Wheel>`; dropping it revokes the target and destroys the window.

Follow `TipWindow::open` in `taskbar/tip.rs` for the window and visual, with no `WS_EX_TRANSPARENT`. Nothing is shaped or drawn until `DragEnter` finds `offered(..)` to be `Some`. Then: a circle (`set_shape` with radius `SIZE / 2`), `pop` from the centre, each `To::label()` in a round label at `slot_centre`, the one under the pointer (`slot_at`) in the accent colour, a close glyph in the middle. Redraw only when the slot changes. The effect is `DROPEFFECT_NONE` with no slot, else copy or link as `shelf/drop.rs::taken` does (make that `pub`). `Drop` on a slot sends `News::Convert`. The window thread is the UI thread, which already has OLE.

- [ ] **Step 1: Write failing test**

```rust
#[test]
fn only_what_can_be_converted_opens_the_ring() {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert!(offered(&s(&["D:\\a.zip"])).is_none());
    assert!(offered(&[]).is_none());
    let (files, to) = offered(&s(&["D:\\a.png", "D:\\b.mp3"])).unwrap();
    assert_eq!(files, s(&["D:\\a.png"]));
    assert!(to.contains(&To::Jpg) && !to.contains(&To::Png));
}
```

  The no-Office case is already pinned by `without_an_office_only_what_windows_can_do_is_offered`; `offered` returns `None` for an empty offer list.
- [ ] **Step 2: Run** `cargo test wheel::window`. Expected: fails to compile.
- [ ] **Step 3: Implement** `offered`, then `Wheel`.
- [ ] **Step 4: Add `#[ignore]` `picture_wheel`** drawing the ring with 5 formats through `painter::shot`, with the drawing in `pub fn draw(p: &mut Painter, offers: &[To], on: Option<usize>)`. Run with `NP_SHOTS`, look at the picture, also with `NP_AS_10=1`.
- [ ] **Step 5: Run** `cargo test`. Expected: PASS.
- [ ] **Step 6: Commit** `feat: the drag wheel's window`

### Task 5: Wiring, switch, words and docs

**Files:**
- Modify: `src/wheel/mod.rs`, `src/events.rs`, `src/app.rs`, `src/tools/panel.rs`, `src/config/mod.rs`, `src/settings/model.rs`, `src/i18n/lang/*.txt`, `README.md`, `CLAUDE.md`
- Delete: the Task 1 live test

**Interfaces:**
- Consumes: `Gesture`, `Wheel`, `News::Convert`, `window::keyhook::KeyHook`.
- Produces: `Config.tools: ToolsCfg { drag_wheel: bool }` (default `false`); `AppEvent::CtrlDown`; `wheel::watch(tx: EventSender) -> Result<KeyHook, String>`.

The hook only sends `CtrlDown` for a Ctrl key-down (once per hold) and always calls the next hook. The app holds `Option<KeyHook>`, made next to `volume_keys` when the switch is on and the Tools tab exists. `CtrlDown` starts `TIMER_WHEEL` (30 ms) unless a fullscreen app is in front or `dragout::running()`. Each tick fills `Look` from `GetAsyncKeyState` (the swapped-buttons setting decides which button, `SM_SWAPBUTTON`) and `GetCursorPos`, with `SM_CXDRAG`/`SM_CYDRAG`; `Open` makes the `Wheel` on the screen under the pointer, `Close` drops it, `Stop` kills the timer. `ToolsPanel` handles `News::Convert` with `take_files` then `start`; when busy it pushes a `PopupKind::Note` with "Wait for this one first".

- [ ] **Step 1: Write failing tests** in `tools/panel.rs` and `config/mod.rs`
  - `a_drop_on_the_wheel_while_busy_keeps_the_job`: on `running()`, the busy path leaves `Work::Running { job: 4, .. }` and one popup. Put that path in `fn refuse_if_busy(&mut self) -> bool` so it is testable without a `Ctx`.
  - `the_drag_wheel_starts_off`: `assert!(!Config::default().tools.drag_wheel)`, and `[tools]\ndrag_wheel = true` parses to `true` with no error.
- [ ] **Step 2: Run** `cargo test`. Expected: fails to compile.
- [ ] **Step 3: Implement** the wiring. Settings row after "Preview files with Space": `k!("Convert with Ctrl+drag")`, `k!("Hold Ctrl and drag files: drop them on a format in the ring")`, `toggle("tools", "drag_wheel", |c| c.tools.drag_wheel)`.
- [ ] **Step 4: Add both strings to the 13 language files**, then `NP_WRITE_KEYS=1 cargo test keys_txt`.
- [ ] **Step 5: Update** README (Tools tab) and CLAUDE.md (`wheel/` in the folder table; the hook and timer under "Light above all"). Delete the Task 1 test.
- [ ] **Step 6: Run** `cargo test` and `cargo test --features store`. Expected: PASS.
- [ ] **Step 7: Try it** with a build run from `target\release`, not the owner's `app\` copy (only one copy runs at a time, so ask before closing theirs): picture, sound, PDF, a `.zip`, a selection box, Ctrl+click, Esc, a screen edge.
- [ ] **Step 8: Commit** `feat: convert with Ctrl+drag`
