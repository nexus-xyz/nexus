# Sticky notes in the PDF reader

Notes are virtual sticky notes laid over a PDF's pages. You can type and draw on them. Each one marks a page or a
passage so you can travel back to it. Pointing at a note makes it see-through. A note can be lifted off and put back
exactly where it was. You can also draw on the page itself, and keep loose notes on the desk beside the book.

This document is the design: the jobs notes do, the data model and its mapping to PDF annotations, how a passage is
found again, storage, export, and how notes live with the reader's other features. Code: `pdf_notes.rs` (the notes
and their storage), `pdf_anchor.rs` (passage anchors), `file_view/pdf_marks.rs` (the hooks the features fill).

## Jobs

Two sources: photos of annotated paper books (dense post-its as flags at the page edges, wide index tabs, working
notes stuck over the text, scratch notes on the desk, colour used as a category) and the research on active reading.

- Marshall's study of over 150 used university textbooks found annotations doing six things: procedural signals
  (what matters, what to reread), placemarks and aids to memory ("remembering to remember"), in-situ problem working,
  records of interpretation, a visible trace of attention, and incidental reflection. Within-text marks (highlights,
  underlines) are the commonest form; removable ones (post-its, bookmarks, loose notes) were noted but not studied.
- O'Hara and Sellen found that paper wins over screens because annotation interleaves with reading and spatial
  layout lets readers move around and compare quickly. Adler and colleagues' diary study found most work reading done
  alongside writing.
- XLibris (Schilit and colleagues) brought free-form ink to "active reading"; LiquidText (Tashman and Edwards) showed
  readers struggling with navigation and with comparing distant parts of a document, and fixed it with spatial
  excerpts.
- Hypothesis anchors web and PDF annotations by quote and position with fuzzy matching, so a note survives edits.

| Job | What does it | How often |
| --- | --- | --- |
| Re-find a place: go back to a definition, a figure, an equation | Flags behind (left edge) and ahead (right edge) at the note's height; the Notes list; find | Many times a session in technical reading; dozens of flags per book |
| Mark what matters | Highlights (a passage without a card), in a colour | The commonest mark: several a chapter |
| Think beside the text: work a step, sketch, check a derivation | A card with ink and words over the page, peeked through to read under it | A few a chapter in technical texts |
| Remember why it mattered | Words on a passage's card, words on a flag's card | For a share of the marks; read again weeks later |
| Keep loose scratch: questions, to-dos, ideas tied to no page | Desk notes | A few a session |
| Sort by meaning | The five hues as categories; the list filters by hue | On every mark; matters when reviewing |
| Index the sections you live in | Cards near a section's start, listed in page order and grouped by chapter | Set once per book |
| Gather it all later: review a chapter, write from it | The Notes list, Markdown export with citations | At the end of a chapter, or when writing |
| Move a note out of the way without losing its place | Lift to the desk and put back exactly | Whenever a card covers what you need for a while |

## Data model

A note has an id (a UUID, the annotation's `/NM`), a hue, what it is tied to (its kind), an optional card, when it was
made and last edited (seconds), and, while lifted, its place on the desk. Places are file (physical) pages from 1 and
points from the page's top left as the reader draws it (crop box and rotation applied), the same space the reader lays
pages out and selects text in. They hold at any zoom, layout and page theme. Every coordinate is kept to 1/64 of a
point, so sums and differences stay exact in an `f32` and the model round-trips through PDF annotations without loss.

| Kind | Tied to | Card | PDF annotation (ISO 32000-2 §12.5) |
| --- | --- | --- | --- |
| Spot card | A point on a page (the card's top left) | Always: words, size in points, ink in card points | `FreeText`: `/Rect` = the card, `/Contents` = its words, `/C` = its hue; its ink an `Ink` with `/IRT` = the card and `/RT /Group` |
| Highlight | A passage (text anchor) | None | `Highlight`: `/QuadPoints` one box per line where the passage is found, `/C`; one annotation per page, later pages replies grouped with the first |
| Passage note | A passage | Words and/or ink, at an offset from the passage's first line, so it follows the passage | `Underline` as above, the card a `FreeText` reply (`/IRT`, `/RT /Group`), its ink an `Ink` reply to the card |
| Page ink | A page | None | `Ink`: `/InkList` in page space, `/BS /W` = width, `/C` = hue |
| Desk note | Nothing: a place on the desk | Always | `Text` (a note icon on the first page, `/Contents` = its words); its ink a hidden `Ink` reply (`/F 2`) |
| Lifted card | Its home (unchanged) and a place on the desk | Its own | Written at its home, as above |

`/M` and `/CreationDate` carry the times, `/NM` the id (a reply's id is the note's with `.card`, `.ink` or `.p<page>`).
`/Popup` is not written; viewers make their own. What no standard key holds goes in one private entry, `/NexusNote`, a
JSON text string: a passage's anchor and its words, a desk note's place and card size, a lifted card's place on the
desk. Another app's annotations (no private entry where one is needed) are left out and counted.

A highlight is a passage note without a card; giving it words or ink gives it a card (one system). A spot or desk note
always has a card; page ink never has one; only a card on a page can be lifted.

## Anchoring a passage

A passage keeps two selectors, as W3C web annotations do: a quote (the passage's words, and up to 32 bytes of the
words before and after) and a position (its page, and where it starts in that page's text). Both read the text as the
reader's find index folds it: lowercase, accents, ligatures and curly quotes undone, a hyphenated word whole, one space
between words. The document's text is its pages' folded texts joined by a space.

Finding it again, each step only when the one before fails:

1. Position: the quote is still where it was.
2. Quote: the exact words anywhere; of several, the one whose context matches best, then the nearest.
3. Near match: at most a quarter of the quote's bytes changed (quotes under 12 bytes only match exactly). Pieces of
   the quote seed candidate places (a place with few changes keeps one piece whole); an edit distance (Sellers) over
   each candidate's window measures it; a score weighs the quote 50, the prefix 20, the suffix 20 and the distance from
   where it was 2, as Hypothesis does. Passages over 256 bytes are found by their head, then their tail where the
   passage's length puts it.

Nothing found makes the note an orphan: it keeps its words and its card, and the Notes list can offer to place it
again. A scan has no text: passages cannot be marked on it, and spot cards, ink and desk notes work as anywhere.

Measured on real PDFs (a 541-page LaTeX textbook, arXiv papers including two pairs of versions, a word-processor
export of a paper typeset at two sizes, a scan), a few hundred random passages each (3 to 30 words):

| Case | Found again | Where it was / exact words / near | Orphans | Right, where checked |
| --- | --- | --- | --- | --- |
| Zoom and layout: 7 layouts (column at 0.5x to 8x, book spreads at 0.75x and 1.5x), the textbook | 100% of 618 glyphs | | | Same glyph in every layout |
| Zoom and layout, a paper | 99.0% of 630 glyphs | | | The 1% are most likely hit-test ties: a glyph's centre inside a neighbour's overlapping box (formulas), tipped by rounding at large zooms |
| Reopening the same file (textbook, paper) | 100% | 300 / 0 / 0 | 0 | 100% |
| A paper, version 1 to version 5 (retypeset for a conference) | 94.3% | 87 / 131 / 65 | 17 | 100% of 278 |
| A paper, version 1 to version 2 (revised text) | 82.3% | 0 / 144 / 103 | 53 | 100% of 204 |
| A LaTeX paper to its text exported from a word processor | 91.7% | 2 / 196 / 77 | 25 | 99.2% of 258 (2 wrong: repeated figure labels, "3x3 conv, 256") |
| The word-processor export at 11 pt to the same at 14 pt (every line and page moved) | 99.7% | 0 / 139 / 160 | 1 | 100% of 199 |
| A paper to a scan of it | 0%: a scan has no text | | 300 | |
| A paper to an unrelated paper (a false match is wrong) | 0.7% | 0 / 0 / 2 | 298 | Both found are the same phrase in two reference lists |

"Right" is checked against an oracle: where the exact words exist in the other copy, the passage must land on one of
them; otherwise a search of the whole text for the best match with at most a quarter changed must agree (an orphan is
right when it finds nothing). The oracle ran on up to 60 passages per pair that have no exact copy; the rest are not
counted. Anchors are in page text, never in screen space, so zoom, layout and theme cannot move them: the layout rows
check that a passage's glyphs, placed on the canvas and hit-tested back, are the same glyphs at every layout. Finding a
passage where it was or by its exact words takes about a millisecond; a near match takes 90 to 290 ms in a debug
build (much less in a release build), so passages are found again off the UI thread.

## Storage

Each PDF's notes are kept in one JSON file named by the hash of its bytes (length and two XXH64 hashes), in a
`pdf-notes` folder beside the app's settings and `pdf-reading.json`. Moving or renaming the file keeps its notes. A
small `paths.json` remembers which bytes each path last had (the last 2,000 paths): a file whose bytes changed (saved
by another app, a new version downloaded over it) carries the notes last kept for its path, and its passages are found
again by their anchors. Notes are never forgotten for lack of room, unlike reading positions.

A file whose bytes change *and* that moves (edited in another app, then renamed) matches neither its bytes nor its
path. The third key covers it: the first half of the PDF's `/ID` in its trailer, which a writer keeps across saves of
the same document, is remembered with each path, and a file that matches neither bytes nor path carries the notes
last kept for a file with the same `/ID`. Not every producer writes one, and a few reuse one across documents, so it
is only ever a fallback after the bytes and the path; an `/ID` under 8 bytes or of one byte repeated (all zeros) is
ignored, as is one written as a literal string rather than hex (writers use hex). Two different documents that share
an `/ID` and neither bytes nor path would share notes: a known limit.

Loading (hashing the bytes and reading the file) runs off the UI thread when the PDF opens; saving runs off it a
second after the last change and at once when the PDF closes, writing a new file and renaming it over the old one.
A file that cannot be read whole (damaged, cut short, written by another version, not text) is moved aside as
`<key>.aside-<seconds>.json` and the PDF opens without notes; nothing is ever written over it. A damaged note is left
out, never the rest: the file with it is moved aside the same way and the rest written back. A `paths.json` that
cannot be read is moved aside too. Each PDF keeps at most 5,000 notes, 20,000 bytes of words per card and 200,000 ink
points altogether (about 1.6 MB): a huge file loads its first notes only.

Tested on generated PDFs (`pdf_notes_recovery_tests.rs`): the notes of every kind come back the same, at the same
place on screen in Continuous, Book and One page, at several zooms, on Light, Sepia and Dark pages, and after the file
is closed, moved to another folder and renamed. Passages of 3 to 30 words, kept through the store, are found again on
changed copies of a generated text (about 7 pages at 11 pt; 2 pages for the slow near-match cases) at least as often as
on the real PDFs above, and the tests hold them to those rates:

| Case (generated) | Compared with | Found again | Where it was / exact words / near |
| --- | --- | --- | --- |
| Reopened (300) | Reopening, 100% | 100% | 300 / 0 / 0 |
| The same text at 14 pt instead of 11 pt (300) | Word export 11 pt to 14 pt, 99.7% | 100% | 0 / 274 / 26 |
| Every line three lines lower, under a running head (300) | Version 1 to 5, 94.3% | 100% | 0 / 290 / 10 |
| A paragraph inserted halfway (300) | Version 1 to 5, 94.3% | 100% | 140 / 159 / 1 |
| A paragraph inserted, saved again and moved: found by `/ID` (300) | Version 1 to 5, 94.3% | 100% | 125 / 175 / 0 |
| A word changed in every other sentence (150) | Version 1 to 2, 82.3% | 99.3% | 1 / 72 / 76 |
| An unrelated text, where a match is wrong (100) | Unrelated paper, 0.7% | 0% | |

Every passage found was checked against where its words are in the copy: all in the right place (the tests allow the
99.2% the design measured at worst). Generated text is kinder than a real revision, which rewrites and cuts: these
rates check the anchors still work as measured, they do not replace the measurements on real PDFs.

## Export

Not part of this batch (notes stay in Nexus), but the model was checked against a prototype writer: notes written into
a copy of the PDF by an incremental update (the original bytes untouched; new annotation objects with appearance
streams, the touched pages again with their `/Annots`, and a cross-reference section, or stream, whose `/Prev` points
at the original's). Pure Rust, hand-written objects, read back with hayro; no new dependency.

Six notes of every kind (a card with words and ink, a highlight and a passage note found by their anchors, page ink,
a lifted card, a desk note with ink: ten annotations) written into a copy of four kinds of PDF, read back and
compared, checked with `qpdf --check`, and drawn by macOS PDFKit (the engine of Preview):

| PDF | Cross-reference | Added | qpdf | PDFKit | Read back |
| --- | --- | --- | --- | --- | --- |
| A generated three-page PDF | Table | about 10 KB | No errors | Every note in its place | Equal |
| A LaTeX paper (arXiv), page 3 | Stream, objects in object streams | 11.3 KB | No errors | Every note in its place: the highlight and the underline on their words, the passage note's card where its offset puts it | Equal |
| A 541-page LaTeX textbook, page 76 | Linearized, streams | 12.0 KB | No errors (no longer linearized, as after any incremental update) | Every note in its place | Equal |
| A word-processor export (Core Graphics), page 2 | Table | 10.9 KB | Only the two warnings the original already has | Every note in its place | Equal |

Not checked: Adobe Acrobat (not installed on the test machine). Known limits of the prototype: a card's words draw
in WinAnsi Helvetica in other viewers, so characters outside Latin-1 show as "?" there (the words stay whole in
`/Contents`); cards export level, without their tilt; a desk note becomes a note icon on the first page, its ink
hidden there; rotated pages are placed by the page's transform but their cards' words are not turned.

## How notes live with the rest of the reader

- **Selection and copy with citation.** Page text copies as before; highlights are tints and never part of a copy.
  A passage note's quote with its words and citation is what the Notes list and the export copy.
- **Find.** Highlights draw under find's tints, and both under the selection, so the current match and a fresh
  selection always show. Highlight hues are the five brand hues; find keeps its own colours. When the current match
  lies under a resting card, that card peeks while the match is current.
- **Order on a page**, bottom to top: the paper, highlights and passage underlines, find's tints, ink on the page,
  the selection, links, cards; over the view (not scrolled), flags and the desk; then popovers. This settles one
  question the prototypes left open (whether highlights draw over or under find's tints): under, so a match is never
  hidden by a highlight. The hook paints them in these layers (`PageMarks::under`, `ink`, `over`) in every layout.
- **Page themes.** Notes keep their hues on Light, Sepia and Dark pages: they are paper on the page. The model keeps
  a hue, not a colour, so a theme can still choose how a hue draws.
- **Layouts.** Places are in page points: Continuous, Book and One page all place notes the same way.
- **Back to page N.** Going to a note (a flag, the list) is a jump Back returns from; editing a note is not.
- **Memory.** Cards and strokes being drawn are elements and paths; finished page ink is one bitmap per page and zoom
  bucket, made on the render thread and counted by the reader's memory cap as its own holder ("note ink"), let go and
  freed like the page drawings. The notes themselves are bounded as above; the folded text a passage anchors to is
  the find index the reader already keeps.
- **Link previews.** A resting card covers its links (no preview under it); peeking with ⌥ reaches them. A flag
  preview and a link preview never show together: the newer closes the older.
- **Contents sidebar.** One sidebar, two tabs: Contents (⌥⌘3) and Notes (⌥⌘4), sharing its width and open state.
- **Focus reading.** Notes, flags and the desk stay; the markup tools stay in the toolbar.

## Interaction

Settled by an interaction prototype in the real reader (branch `proto/pdf-notes-interaction`, never merged), with
notes laid on the 541-page textbook. Timings come from an unoptimized test build, so they are upper bounds; everything
about people (Fitts's law, keystroke-level models) is a model, not a user study.

### What was measured

| Choice | Measurement | Decision |
| --- | --- | --- |
| Peek opacity | Contrast of every glyph's ink against its ground under a note at opacities 0.06 to 0.30, five hues, three page themes, 21 text pages. At 0.16: Light 8.8:1 (64% of the page's own), Sepia 3.8:1 (76%), Dark 4.5:1 (76%); hue changes it by under 0.1 | 0.16: the largest that keeps 4.5:1 or 75% of the page's own contrast on every theme. The note's own words then read at 1.3:1, a watermark that doesn't compete |
| Peek visibility | The faded fill stands off the paper by too little on Light and Sepia to see | Keep a 1 px edge in the note's hue at full opacity while it peeks |
| Peek trigger | Hover alone, hover plus ⌥, ⌥ alone (all built). A pass over a card dwells about 150 ms | Hover after a 150 ms dwell (so a passing pointer doesn't blink it), and ⌥ held to peek every note on the pages shown |
| Peek timing | The standard fade (150 ms) turns around mid-way | That fade, no other constant |
| The note being edited | Contrast matters only for notes read under | It stays solid, level, with a 1.5 px ring |
| Tilt | GPUI turns no box, only paths: a -2° fill path with level words reads as paper on the real book | -2° at rest, level while edited; the words don't turn (the one compromise of the look) |
| Lift gesture | Keystroke model: L 2.7 s, drag to the desk 3.0 s, a menu 3.5 s | L (again puts it back), a drag where a desk shows, and a menu item, all one action |
| Where a lifted note parks | The ground beside the pages: 8 px at Fit width, 245 to 365 px in a book at 58% | On the ground right of the pages when it fits a card; else a "Desk · N" pile at the view's bottom right that opens into a column. Always in the Notes list under "On the desk" |
| Put back | 1,623 homes x 22 zooms x 2 layouts x 3 widths: 0 misses, bitwise-equal pixels after zooming away and back | The home (page and points) is never touched while lifted; nothing in pixels is stored |
| Flag place | Book, One page and any page shown whole: page coordinates; Continuous zoomed past the view: the page's height maps onto the view's | Left edge for notes behind the pages shown, right for ahead, at the note's height share |
| Flag size | Fitts's law, mouse and trackpad, 177 to 532 px away: 28 px wide costs 5% over a 32 px button, 24 px tall 9 to 11% | 28 x 24 px; the reach shrinks to keep 4 px off the text (never under 20) |
| Flag crowding | 60 clustered notes: about half keep their own flag at 58% in a book, 65% at 720 px | In height order, each pushed down at most one flag height, else it joins the flag above as a stack (resting on a stack lists its notes) |
| Ink smoothing | One-euro filter, 32 ns an event; at min cutoff 1 Hz and β 0.02 it keeps 92% of the path with a 2.6 px lag | One-euro (1 Hz, 0.02, 1 Hz) per axis in page points, then Catmull-Rom curves, 1.6 pt wide |
| Ink latency | A frame with the live stroke alone: 3.4 ms; 100 finished strokes as paths 56 ms, 1000 535 ms; as one bitmap a page: 3.4 to 3.5 ms | Finished strokes become one bitmap per page and zoom bucket, drawn on the render thread; only the live stroke is a path. Under one frame at any stroke count |
| Ink drawing | A Retina page: 1 stroke 41 ms, 1000 strokes 1.7 s (debug, off the UI thread); a stroke added to a kept bitmap about 2 ms | Each finished stroke is added to the kept bitmap; it is drawn whole again only on a zoom change |
| Pressure | GPUI's pointer events carry none, and a tablet's pressure never reaches it | Constant width for now |
| Re-finding (model) | A flag 2.2 s (in a stack 3.2 s); the Notes list 4.8 s; find by the passage's rarest word, median 6.7 s | Flags for the near and often used, the Notes list as the reliable (and accessible) way, find for text never noted. Every jump pushes Back |
| VoiceOver | The accessibility tree: cards and flags with a role and a label appear (cards as document notes); painted ink does not; nothing is reached by Tab | Cards and flags are elements with a role and a label; the Notes list's rows are the keyboard path (↑ ↓, Enter jumps); ink gets a text summary on its card |

Not measured: GPU time and true pointer-to-photon latency, trackpad pressure, VoiceOver speaking (the tree it reads
was checked), and flags in One page (it follows the Book rules).

### States

| State | Looks | Enters | Leaves |
| --- | --- | --- | --- |
| Resting | Solid card in its hue, -2° fill, soft shadow, level words; covers the page | Made; Esc from editing; Put back | Dwell (peek), click (editing), L (lifted) |
| Peek | Fill and words at 0.16, a 1 px edge at full opacity; clicks still reach it | The pointer rests 150 ms, or ⌥ held | The pointer leaves or ⌥ is let go: back over 150 ms |
| Editing | Level, solid, a 1.5 px ring; a strip above with the five hues, Pen and Eraser | Click a note, Enter on a selected note, a new note | Esc, a click outside, ⌘Enter |
| Lifted | A dashed outline in its hue at its home; the card on the desk with Put back | L, a drag off the page, the menu | Put back, L again, a drag back onto the page (the drop becomes its home) |
| Flag preview | A popover beside the flag: the printed page and the note's words | Rest on a flag 400 ms, as on a link | Leave it (200 ms grace), or click (jumps) |
| Passage note | Underlined 2 px in its hue, a 6 x 14 px line flag in the margin; a card only with words | Select text, then Add note or a highlight key | Delete; its text not found again makes it an orphan in the list |

### Keys

On the page (none clash with the reader's or the window's keys):

| Key | Does |
| --- | --- |
| N | The Note tool for one note: the next click places it (with a selection, a note on the passage) |
| P / E | Pen / Eraser (toggle) |
| 1 to 5 | With a selection, highlight it in hue 1 to 5; with a note selected, recolour it |
| H | Highlight the selection in the last hue used |
| L | Lift the note under the pointer (or the selected one); on a lifted note, put it back |
| ] / [ | Next / previous note in page order (a jump Back returns from); ⌘[ and ⌘] stay Back and Forward |
| ⌥ (held) | Peek every note on the pages shown |
| Enter | Edit the selected note |
| ⌫ | Delete the selected note or highlight (⌘Z brings it back) |
| ⌥⌘4 | The sidebar's Notes tab |

### Esc, most local first (each step stops the key)

1. A drag in progress (lifting, moving, a stroke): cancel it.
2. Editing a note: end editing, keeping what was typed.
3. A popover: flag preview, link preview, a menu, the open desk pile.
4. A tool (Note, Pen, Eraser): back to the pointer.
5. A selected note or highlight: deselect.
6. The find bar.
7. The go-to-page field: closes only the field.
8. The sidebar's filter, then an overlaid sidebar.
9. The window: drawer, focus reading, a maximized pane. The reader answers that it takes Esc while any of steps 1 to 5
   applies, so focus reading never leaves first.

## Provisional choices

These are defaults taken while the owner was away. Each is one constant or enum, easy to change.

| Choice | Default (PROVISIONAL) | How to change it |
| --- | --- | --- |
| Look | Flat colour cards, a slight tilt (-2°) and a soft shadow, as in the mock; the five brand hues | `pdf_notes::Hue::rgb`, `pdf_notes::CARD_SIZE`; the tilt and shadow where cards are drawn |
| Default colour | Apricot | `#[default]` on `pdf_notes::Hue` |
| Name | "Notes" in the interface (the tab, the tool, menu items) | The labels where the tools and the tab are drawn |
| One system | A highlight is a passage note without a card; words give it a card | `pdf_notes::Note::is_highlight`; the mapping in `to_annotations` (Highlight vs Underline) |
| Writing into the PDF | Not in this batch: notes are kept in Nexus only, beside `pdf-reading.json` | The export prototype; `pdf_notes::to_annotations` is the model it writes |
| Sync and sharing | None: notes stay on this computer | `pdf_notes::folder` |
| A notes file that cannot be read | Moved aside as `<key>.aside-<seconds>.json`, kept for good (never cleaned up) | `pdf_notes::keep_aside` |
| The `/ID` key | A fallback after the bytes and the path; an `/ID` under 8 bytes, of one repeated byte or not in hex is ignored | `pdf_notes::id_of`, the order in `pdf_notes::load_from_id` |

## References

- C. C. Marshall, "Annotation: from paper books to the digital library", ACM Digital Libraries 1997.
- K. O'Hara and A. Sellen, "A comparison of reading paper and online documents", CHI 1997.
- A. Adler, A. Gujar, B. Harrison, K. O'Hara and A. Sellen, "A diary study of work-related reading", CHI 1998.
- B. Schilit, G. Golovchinsky and M. Price, "Beyond paper: supporting active reading with free form digital ink
  annotations", CHI 1998.
- C. Tashman and W. K. Edwards, "LiquidText: a flexible, multitouch environment to support active reading", CHI 2011.
- W3C, "Web Annotation Data Model", 2017: TextQuoteSelector and TextPositionSelector.
- Hypothesis, fuzzy anchoring of annotations (quote, prefix, suffix and position).
- ISO 32000-2:2020, §7.5.6 (incremental updates) and §12.5 (annotations).
