# PDF tools and cropping on the drag ring: design

Groups two and three of what Filee has and we lack, in the order the owner
agreed to on 2026-12-25 and asked to go on with on 2026-12-26. Group one is
`2026-12-25-wheel-tools-design.md`, and its rules hold here too: beside the
original, never over anything, originals only read, no other programs, nothing
online, and a stopped job leaves nothing. E-books, CAD, 3D, maps and fonts stay
out.

## What the user sees

On the ring's tools:

- **Several PDFs: "One PDF".** All pages in one file, the files in the order of
  their names, as Explorer counts (2 before 10). Called after their folder, like
  the ZIP: the order of a drag starts with the file that was grabbed, and says
  nothing.
- **PDFs: "Page by page".** A folder with a PDF of each page.
- **One PDF: "Choose pages".** The island opens on a field for the pages: `1-3, 5`,
  `8-` to the end, `5, 1` in that order. Below it: how many that makes.
- **Pictures: "Crop and size".** The island opens on the picture with a frame to
  drag, a size from 10 to 100 %, and a quality where the result is a JPG. With
  several pictures there is no frame: one frame would not suit them all.

The island stays open while it asks. X, another tab, or closing it puts it away.

## PDFs: our own reader

Approaches:

1. **Copying the objects a page needs, by hand** (chosen). Text stays text,
   pictures keep their quality, and a page costs what it cost. The deflate it
   needs is there already (`miniz_oxide`).
2. Drawing each page as a picture with Windows: easy, but text could no longer
   be selected or searched, and files would grow.
3. A PDF crate: `lopdf` brings a dozen others.

What it must get right:

- Tables of both kinds, packed objects, files saved several times. A broken table is
  made again by looking through the file, as readers do.
- What a page inherits (size, turn, fonts) goes with it.
- A link to a page that isn't taken goes nowhere, and doesn't bring that page along.
  Links by name are written out as places, as the list of names isn't kept.
- Form fields keep working, and hidden layers stay hidden.
- **Not kept:** bookmarks, page labels, attachments, signatures (a changed file breaks
  them anyway) and tags for screen readers.
- A PDF with a password or one protected against changes is refused with a message.
- **Before a file gets its name, Windows' own reader opens it and counts the
  pages.** If that is wrong, nothing is made and the message says so.

## Cropping

- In parts of the upright picture, not pixels, so the small preview will do.
- Cut first, then made smaller. Format as for the other picture tools.
- The frame: its corners and sides are dragged, inside it moves, outside it
  begins a new one.
