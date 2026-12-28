# Tools on the drag wheel: design

Approved by the owner on 2026-12-25, as the first of three groups of what Filee
has and we lack. PDF tools and cropping come later; e-books, CAD, 3D, maps and
fonts only when one is really needed.

## Why

The ring (`2026-12-25-drag-wheel-design.md`) changes a file's format. The small
jobs people do every day, such as making a photo smaller to send it, or putting files in a ZIP,
should be the same gesture.

## What the user sees

- The ring has two faces: formats, and tools. While dragging, **Tab** turns it
  over. A small "Tab" under the X says so, only when there are two faces.
- Files with no format to offer (a .exe, a folder, a mixed lot) open the ring on
  its tools at once.
- **Pictures:** half size; smaller file; black and white; without the details
  the camera wrote (place, camera, time).
- **Films:** a GIF, 12 pictures a second, at most 480 wide, never enlarged.
  "MP4 720p" is there already, among the formats.
- **Any files and folders:** one ZIP of all that was dragged.

## Rules

- As before: beside the original, never over anything, originals only read, no
  other programs, nothing online. A job can be stopped and leaves nothing.
- Half size, black and white and "no details" keep the file's format where we
  can write it (JPG, PNG, BMP, TIFF); else PNG if it is see-through, JPG if not.
- Smaller file is a JPG at quality 70, at full size. If that isn't smaller than the
  original, nothing is made and the popup says so.
- Picture tools leave .gif alone: they would lose its movement.
- GIF: films up to one minute. A longer one is refused with a message, not cut.
- ZIP: every dragged item, folders with all in them. A single dragged .zip, .7z
  or .rar gets no ZIP offer, so it opens no ring. If a file can't be read, no ZIP
  is made and the message names the file: a ZIP must never lack something silently.
- ZIP name: the item's own when it is one, else the folder's they are in.
- Tab is kept from the program below only while a ring is on screen. Alt+Tab
  always works. The hook otherwise only listens.
- The tools are on the ring only, not in the Tools tab.

## The look

The owner asked for a better-looking ring (2026-12-25); how is our call.

- A real ring of slices instead of loose discs: each choice is a slice of the
  band between the middle and the rim, with an even gap to its neighbours.
- Each slice has an icon for what it makes above its words.
- The slice under the pointer fills with the accent colour, its icon and words
  in a colour that reads on it; the others stay a faint tint of the text colour.
- The middle is a small round hub with the X, and "Tab" with two dots (one for
  each face, the current one bright) when there are two faces.
- A hairline around the rim sets the ring off from a dark or a light desktop.
- It follows the theme, and stays 260 wide with the slots where they are now.

## Approaches for the ZIP

1. **Our own writer with the crate `miniz_oxide`** (chosen): exact progress,
   stops at once, right names. Costs a few tens of KB.
2. Windows' `tar.exe`: no crate, but tried and found wanting: names that start
   with `-` or `@` need `./`, and Explorer shows such a ZIP as empty.
3. Explorer's "compressed folder": shows its own windows and doesn't say when it
   is done.
