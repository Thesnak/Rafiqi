# Wheel Tools Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The drag ring gets a second face with everyday tools: four for pictures, a GIF from a film, and a ZIP of anything.

**Architecture:** Each tool is a new `To` in the existing converter (`src/tools/convert.rs`), so jobs, progress, stopping and popups work as they do. The ring holds a list of choices per face; the keyboard hook takes Tab while a ring is shown and the wheel's timer turns the ring over.

**Tech Stack:** Rust 2024, `windows` 0.101 (WIC, Windows.Media.Editing), `miniz_oxide` 0.8 (deflate only).

**Spec:** `docs/superpowers/specs/2026-12-25-wheel-tools-design.md`

## Global Constraints

- Results go beside the original, nothing is overwritten, originals are only read. A stopped or failed job leaves no file.
- No other programs are started, nothing goes online. The only new crate is `miniz_oxide`.
- Never block the UI thread; jobs run in `convert::start`'s thread.
- The switch `[tools] drag_wheel` (off by default) covers all of it.
- Every user-visible word goes through `tr`/`trf`/`k!` with a literal and into all 12 translation files in `src/i18n/lang`, then `NP_WRITE_KEYS=1 cargo test keys_txt`.
- Keep each file's line endings (CRLF or LF). Comments are short plain English and say why. Test names are sentences about behaviour.
- No code copied from Filee. Tests use only files they make themselves, in a temp folder they remove.
- Agents do not commit (the controller commits at the end, as the owner asked on 2026-12-25). Do not push, or start or stop pixelperch.exe (the owner is using it). The running exe locks `target\release`: never build release there.

## Review Focus

1. Tab pressed when no ring is shown, Alt+Tab, and Tab held down: programs get their keys as always; one press turns the ring once. (Task 4)
2. A folder holding a junction to its own parent, empty folders, files over 4 GB, Arabic names: a ZIP that Explorer and .NET open, no endless loop. (Task 1)
3. A see-through PNG, a photo turned by EXIF, a 1-pixel picture, an already tiny JPG. (Task 2)
4. A film of a few frames, an upright film, one with no picture track, one longer than a minute. (Task 3)
5. The same files dragged with a .exe among them: picture tools take only the pictures, ZIP takes all. (Tasks 2, 4)

---

### Task 1: The ZIP writer

**Files:**
- Create: `src/tools/zip.rs`
- Modify: `src/tools/mod.rs` (`pub mod zip;`), `Cargo.toml` (`miniz_oxide`, default features off as far as streaming compression allows)

**Interfaces:**
- Produces: `pub enum Trouble { Stopped, Read(PathBuf, io::Error), Write(io::Error) }`; `pub fn write(items: &[PathBuf], out: &Path, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<(), Trouble>` which fills the existing empty file `out`.

Decisions: names are relative to each item's parent, with `/`, UTF-8 flag set (bit 11), no leading `./`; a folder also gets an entry ending in `/`. Two items of one name: the second becomes `a (2).txt`. Reparse-point folders (junctions, symbolic links) are left out; other reparse points such as OneDrive files are read. Streams in blocks (at most 256 KB in memory per file), looks at `stop` in every block. Files whose ending is jpg, jpeg, png, gif, webp, heic, mp4, mov, mkv, webm, mp3, m4a, zip, 7z, rar, docx, xlsx or pptx are stored, the rest deflated at level 6. Since sizes come after the data, seek back and fill in the local header. ZIP64 fields for sizes or offsets of 0xFFFFFFFF or more and more than 65,535 entries; decide per file from its length with room to spare. Modified time in local time, DOS format, 1980 at the earliest. Progress is bytes read of all bytes.

- [ ] **Step 1: Failing tests** in `zip.rs`, reading the result back with a small test-only reader (central directory, inflate with `miniz_oxide::inflate`):
  - `what_goes_in_comes_out`: a text file of 100,000 bytes, an empty file, `صورة عيد.txt`, `-a.txt`, `@b.txt`, a folder with a file and an empty folder inside: names, bytes and CRCs equal; no name starts with `.`; the flag bit 11 is set
  - `pictures_are_stored_and_text_is_squeezed`: method 0 for `.jpg`, 8 for `.txt`
  - `two_of_one_name_are_both_kept`
  - `a_stopped_one_says_so`: `stop` set → `Trouble::Stopped`
  - `a_file_that_cannot_be_read_is_named`: a file opened with `share_mode(0)` → `Trouble::Read(path, _)`
  - `a_link_to_a_folder_is_not_followed` (make a junction with `cmd /c mklink /J`)
  - `large_sizes_get_the_long_fields`: a pure test of the header bytes for a length over 4 GB, no such file made
- [ ] **Step 2:** `cargo test tools::zip` fails to compile
- [ ] **Step 3:** Implement
- [ ] **Step 4:** `cargo test tools::zip` passes. Add `#[ignore]`d `explorer_and_dotnet_open_it` that makes one ZIP in `.tmp\zip` and checks it with PowerShell's `[IO.Compression.ZipFile]` and `Shell.Application`; run it once

### Task 2: Picture tools and the ZIP in the converter

**Files:**
- Modify: `src/render/picture.rs`, `src/tools/convert.rs`, `src/tools/panel.rs`, `src/tools/mod.rs`, whatever matches `To` or `Kind` exhaustively, `src/i18n/lang/*`

**Interfaces:**
- Consumes: `zip::write`, `zip::Trouble`
- Produces:
  - `To::{Half, Smaller, Gray, Clean, Zip}` with labels `tr("Half size")`, `tr("Smaller file")`, `tr("Black and white")`, `tr("No photo details")`, `"ZIP"`
  - `Kind::Any` (files and folders of every sort; `is_document()` false; `offers` gives none; called `"{} files"` when several)
  - `pub fn tools(files: &[String]) -> Vec<(To, Kind, Vec<String>)>`: what the tools face offers, in the order Half, Smaller, Gray, Clean, Zip, each with the files it takes: picture tools the pictures of `together` when its kind is `Picture`, without `.gif`; Zip all files with `Kind::Any`
  - `News::Convert { files: Vec<String>, kind: Kind, to: To }`; the panel starts exactly that job without asking `together` again
  - `picture::encode` gains a JPEG quality (`f32`), existing callers pass `JPEG_QUALITY`

Decisions: results are named with `free_name` as today (`photo (2).jpg`). `ending` for these depends on the file and its pixels: jpg/jpeg/jfif → jpg, png, bmp, tif/tiff → tiff, anything else png if any pixel is see-through, else jpg; Smaller always jpg. Half: each side halved, at least 1. Gray: 0.299 R + 0.587 G + 0.114 B, alpha kept. Clean: written anew at quality 0.95, upright; nothing of the metadata is copied. Smaller: quality 0.70; not fewer bytes than the original → `tr("That picture can't be made smaller")`. One ZIP for the whole job (as several pictures become one PDF); `Trouble::Read` → `trf("This file can't be read: {}", …)` with the file's name only; name: one item its stem (a folder its whole name), several the parent folder's name, `tr("Files")` at a drive's root. A failed `Kind::Any` job leaves the Tools tab empty with the trouble shown, since it has no formats to offer. `wheel/window.rs` changes only as far as it must to compile (the ring gets the tools in Task 4).

- [ ] **Step 1: Failing tests**
  - `tools_take_what_they_can_use`: `["a.exe","b.png","c.jpg"]` → picture tools with b and c, Zip with all three; `["a.gif"]` → Zip only; `["a.zip"]` → none; `["a.zip","b.zip"]` → Zip; `["folder"]` → Zip
  - `half_is_half_and_keeps_the_format`: 5×3 PNG → 2×1 PNG; 1×1 stays 1×1
  - `grey_has_no_colour_and_keeps_what_is_see_through`
  - `no_details_are_left`: a JPG written with an EXIF orientation of 6 and GPS through WIC's metadata writer → upright result without any metadata query result for `/app1`
  - `a_smaller_file_is_smaller_or_not_made`: noise PNG shrinks; a JPG already at quality 0.3 → the message, no file left
  - `a_zip_holds_all_that_was_dragged`, `a_zip_is_named_after_what_is_in_it`, `a_stopped_zip_leaves_nothing`
- [ ] **Step 2:** They fail. **Step 3:** Implement. **Step 4:** Translations and `keys_txt`; `cargo test` passes

### Task 3: A GIF from a film

**Files:**
- Create: `src/tools/gif.rs`
- Modify: `src/tools/mod.rs`, `src/tools/convert.rs`, `Cargo.toml` (`Media_Editing` feature), `src/i18n/lang/*`

**Interfaces:**
- Produces: `To::Gif` (label `"GIF"`, ending `gif`); `pub fn make(from: &Path, out: &Path, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<(), String>` (empty error: stopped); `tools()` gives it for `Kind::Video`, before Zip, with the films only

Decisions: frames from `Windows.Media.Editing.MediaComposition` (`GetThumbnailsAsync`, `NearestFrame`), asked for in small groups so stopping is quick and memory stays flat; each is decoded with WIC. If that takes more than 60 ms a frame on a 1080p film, use `IMFSourceReader` instead and say so in the report. Written frame by frame with WIC's GIF encoder: `/appext/Application` = `NETSCAPE2.0` with endless looping, `/grctlext/Delay`, a median-cut palette per frame, error-diffusion dithering. Delays are whole hundredths: 8, 8, 9 repeating is 12 a second. Longer than 60 s: `tr("That film is too long for a GIF (one minute at most)")`; no picture track or unreadable: `tr("This file couldn't be converted")`.

- [ ] **Step 1: Failing tests**
  - `twelve_pictures_a_second`: pure: delays of 12 frames add up to 100; frame times for 2.5 s are 30, all inside the film; a film shorter than one frame gives one
  - `never_wider_than_480_and_never_enlarged`: 1920×1080 → 480×270; 1080×1920 → 480×853 or 854; 320×240 stays
  - `a_film_becomes_a_moving_picture`: the test makes a 1 s film of coloured frames with `MediaComposition` (`MediaClip::CreateFromColor`) in its temp folder; the GIF has 12 frames, loops, has the right size, and its colour matches
  - `a_long_film_is_refused` (a composition of 61 s of one colour), `a_stopped_gif_leaves_nothing`
- [ ] **Step 2:** They fail. **Step 3:** Implement. **Step 4:** Translations, `keys_txt`, `cargo test` passes; report ms per frame

### Task 4: The ring's second face

**Files:**
- Modify: `src/wheel/mod.rs`, `src/wheel/window.rs`, `src/wheel/layout.rs` if needed, `src/i18n/lang/*`, `README.md`, `CLAUDE.md`, the first design's rule "only what can be converted" is superseded by this spec (leave that file alone)

**Interfaces:**
- Consumes: `convert::tools`, `convert::offers`, `News::Convert { files, kind, to }`
- Produces: `struct Choice { files: Vec<String>, kind: Kind, to: To }`; `fn faces(files: &[String]) -> Vec<Vec<Choice>>` (formats then tools, empty ones left out; empty = no ring)

Decisions: the hook swallows Tab (down, its repeats, and the matching up) only while a ring is visible (`static SHOWN: AtomicBool`, set in `open_ring`, cleared by `hide`, a drop, and `Wheel`'s drop), only as `WM_KEYDOWN`/`WM_KEYUP` with Alt up; a first down sets `static FLIP`, and the next `Drag::tick` turns the ring over. A press whose down was swallowed has its up swallowed even if the ring has gone. The ring's state is shared between `Target` and `Wheel`; turning redraws and works out the slot under the pointer again from where it last was, so a drop without another move goes to the new face's choice; what `Aim` has earned stays. Labels may take two lines inside the circle and shrink to 9 DIP before they are cut with "…". Under the X, "Tab" in the subtext colour at 10 DIP, only with two faces. `offered`'s old callers and tests move to `faces`.

- [ ] **Step 1: Failing tests**
  - `each_face_has_what_fits`: png → two faces, tools of five; `.exe` → one face, ZIP; `a.zip` → none; `["a.exe","b.png"]` → the ZIP choice has both files, the others one
  - `tab_turns_the_ring_once_and_is_kept_from_the_program_below`: pure function over (vk, message, alt, shown) with repeats, up after the ring has gone, Alt+Tab, and Tab without a ring
  - `turning_keeps_the_aim`: slot recomputed for the other face's count at the same point
- [ ] **Step 2:** They fail. **Step 3:** Implement
- [ ] **Step 4:** Extend `picture_wheel` to draw the tools face of a picture and of a film in English, Arabic, German and Russian; look at the pictures (`NP_SHOTS`), no word may leave its circle
- [ ] **Step 5:** README (the Ctrl+drag paragraph) and CLAUDE.md (`wheel/` row; "Light above all": Tab is swallowed only while a ring is shown; `miniz_oxide` and why); `cargo test` and `cargo test --features store` pass, no warnings

### Task 5: The ring's look

**Files:**
- Modify: `src/wheel/window.rs` (`draw`), `src/wheel/layout.rs`; create `src/wheel/look.rs` if `draw` and its helpers pass about 100 lines

**Interfaces:**
- Consumes: Task 4's faces and `draw`
- Produces: `layout::slice(i, count) -> Vec<Vector2>`: the outline of a slice around the centre, in DIP, for `Painter::fill_polygon`; `fn glyph(to: To) -> char`

Decisions: the band goes from 46 to 124 DIP from the centre, slices 5 DIP apart along their whole edges (parallel gaps, not a fixed angle), corners rounded by about 8 DIP, arcs in steps fine enough to look round at 200%. One choice alone is the whole band without a gap. Resting slices: text colour at alpha 0x14; the chosen one: accent, with ink from `ink_on`. Icon 18 DIP above a label of 11 DIP at weight 600 (two lines and shrinking as in Task 4), the pair centred at `LABEL_AT`. Hub: circle of 34 DIP, text colour at 0x10, X of 14 DIP; with two faces the X moves up a little, below it "Tab" at 10 DIP and two dots of 2 DIP radius. Rim: a circle line of 1 DIP inside the edge, text colour at 0x24. Icons come from Segoe Fluent Icons, checked to exist in Segoe MDL2 Assets too or given an `old_glyph`. What can be chosen stays as `slot_at` says: the gaps are only drawn. Colours come from the theme alone.

- [ ] **Step 1: Failing tests:** `slices_do_not_touch_and_stay_in_the_band` (counts 1 to 7: every point 46 to 124 from the centre, neighbours at least 4 apart), `every_slice_holds_its_slots_centre`, `every_choice_has_an_icon`
- [ ] **Step 2:** They fail. **Step 3:** Implement
- [ ] **Step 4:** Draw `picture_wheel` for 1, 2, 4, 5 and 7 choices, both faces, dark and light theme, English and Arabic; look at every picture and correct what is cramped, cut or uneven. `cargo test` passes, no warnings

### Task 6: Live check (the controller, not a subagent)

- [ ] Release build in a folder of its own; with the owner's yes, swap the trial copy and drag for real: Tab with a picture, each picture tool, ZIP with a folder and an .exe, GIF from a film, a drop on a cut corner, a quick Esc
