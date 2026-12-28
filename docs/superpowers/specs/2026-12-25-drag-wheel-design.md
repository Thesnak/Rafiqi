# The drag wheel: design

Approved by the owner on 2026-12-25.

## Why

Converting a file today means opening the island, dragging the file onto it and
picking a format. Filee (https://github.com/KnifeLemon/Filee, MIT) does it in
one gesture: hold Ctrl, drag, drop on a format in a ring at the pointer. We
want that gesture on top of the converter we already have.

## What the user sees

- Hold Ctrl and drag files from any folder: a round glass ring opens around the
  pointer with the formats that fit them (`convert::together`, `convert::offers`).
- Drop on a format: the conversion starts, as in the Tools tab. The result is
  saved next to the original, which stays. The usual popup says how it went, and
  the Tools tab shows progress and Cancel.
- The middle of the ring cancels. Letting the button go anywhere else, or Esc,
  closes the ring and leaves the drag to whatever is below.
- Settings has a switch. It starts off, as other new popups do.

## Rules

- A dropped file is never moved (`shelf/drop.rs`, `taken`).
- Nothing shows unless a real file drag with at least one format to offer is
  under way. Ctrl-dragging a selection box or text shows nothing.
- Our own drags (`dragout::running`) and fullscreen games are left alone.
- While a job runs, another drop says to wait.
- The ring stays on the screen the pointer is on, even at its edges.
- The wheel needs the Tools tab. With the tab off, there is no wheel.
- Costs nothing while the switch is off, and no mouse hook when it is on.

## Not in this version

New formats, presets, cropping, watch folders, right-click menu, command line,
dragging from a browser.

## Approaches

1. **The wheel over the current converter** (chosen): Filee's best part, no new
   dependencies; only our formats.
2. The wheel and more formats: more work, and some need FFmpeg and the like.
3. Filee rewritten in Rust: nearly all its features, but a very large project
   that would end the small download.

## How (the builder's choice, open to change in the plan)

- A keyboard hook (`window/keyhook.rs`) notices Ctrl. Only while Ctrl is held, a
  short timer checks whether the left button is down and the pointer has moved.
- Then a window of our own opens around the pointer, drawn with nothing, with a
  drop target on it. Only a real OLE drag reaches it, and only then is the ring
  drawn. This must be tried first: it is the one unproven part.
- The window is made like the dock's tip (`taskbar/tip.rs`): a circle of glass,
  with the formats as round labels, hit by angle. No new drawing primitives.
- The drop goes to the Tools panel as files and a format.
- No code is copied from Filee.
