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

Loading (hashing the bytes and reading the file) runs off the UI thread when the PDF opens; saving runs off it a
second after the last change and at once when the PDF closes, writing a new file and renaming it over the old one. A
damaged note is left out, never the rest. Each PDF keeps at most 5,000 notes, 20,000 bytes of words per card and
200,000 ink points altogether (about 1.6 MB): a huge or damaged file loads its first notes only.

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
  selection always show. Highlight hues are the five brand hues; find keeps its own colours.
- **Page themes.** Notes keep their hues on Light, Sepia and Dark pages: they are paper on the page. The model keeps
  a hue, not a colour, so a theme can still choose how a hue draws.
- **Layouts.** Places are in page points: Continuous, Book and One page all place notes the same way.
- **Back to page N.** Going to a note (a flag, the list) is a jump Back returns from; editing a note is not.
- **Memory.** Cards and strokes being drawn are elements and paths; finished page ink is one bitmap per page and zoom
  bucket, counted in the reader's page budget and freed with the page's drawings. The notes themselves are bounded as
  above; the folded text a passage anchors to is the find index the reader already keeps.

## Interaction

To be filled from the interaction prototypes: states, keys, the Esc order, peek, lift and put back, flags, the desk,
and the measurements behind them.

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
