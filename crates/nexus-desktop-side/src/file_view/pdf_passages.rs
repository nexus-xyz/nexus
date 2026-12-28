//! The PDF reader's passages: highlights and passage notes. Selecting text offers the five note colours and Add note,
//! in a small strip under the selection and in the right-click menu; keys 1 to 5 highlight it in each colour, H in the
//! last one used. A highlight tints its passage in its colour; a passage note (a passage with words, so with a card)
//! underlines it. Each marks its first line with a small flag in the page's outer margin; a passage note's flag is a
//! marker, and resting on it shows the note's words. Clicking a highlight or its flag opens a popover to recolour it or
//! delete it; while it shows, 1 to 5 recolour it.
//!
//! One system: a highlight is a passage note without a card (`pdf_notes::Note::is_highlight`). Add note gives it one,
//! a note card (`pdf_cards::card`) at its offset from the passage where it is found now (`card_at`); a card left without
//! words or ink gives it back.
//!
//! A passage is kept by its text anchor (`pdf_anchor.rs`), never by a place on screen, so it follows its words through
//! zoom, layout and page theme, and finds them again when the PDF opens. Where each passage is now is kept as the glyphs
//! it covers on each of its pages (`Span`): a passage marked now takes the selection's; one loaded is found off the UI
//! thread over the find index (`pdf_find::PageIndex`), where it was as soon as its pages are indexed, else anywhere
//! once every page is (a near match takes up to a few hundred milliseconds in a debug build). Found nowhere, it is an
//! orphan: it keeps its words, and draws nothing.

use std::collections::{HashMap, HashSet};

use super::super::pdf::PageGlyph;
use super::super::pdf_anchor::{self, DocText, Found, Lead, Leaf, TextAnchor};
use super::super::pdf_engine::PageText;
use super::super::pdf_find::PageIndex;
use super::super::pdf_notes::{CARD_INK, CARD_SIZE, Card, Hue, Kind, Note, NoteId, Notes, PagePoint, Passage};
use super::super::reader::{self, Mark};
use super::pdf_marks::{PageMarks, PagePlace};
use super::*;

// Highlight the selection on a PDF page in one of the five colours, or in the last one used (`main.rs`).
actions!(
    file_view,
    [
        HighlightPdfApricot,
        HighlightPdfIce,
        HighlightPdfMint,
        HighlightPdfIris,
        HighlightPdfOrchid,
        HighlightPdf
    ]
);

/// The keys that highlight the selection in each colour, in `Hue::ALL`'s order, and in the last one used. They work
/// where the page's other plain keys do (`pdf_cards::NOTE_KEYS_CONTEXT`): never in a card's words being typed.
pub const HUE_KEYS: [&str; 5] = ["1", "2", "3", "4", "5"];
pub const LAST_HUE_KEYS: &str = "h";

/// How strongly a highlight tints its passage: its colour at this opacity, on every page theme. PROVISIONAL.
const HIGHLIGHT_ALPHA: f32 = 0.4;
/// A passage note's underline, in logical pixels.
const UNDERLINE: f32 = 2.;
/// The line flag at a passage's first line (the mock's 6 x 14), and how far out from the page's text it sits, in
/// logical pixels.
const FLAG: (f32, f32) = (6., 14.);
const FLAG_GAP: f32 = 6.;
/// A passage note's marker in the margin, square, in logical pixels.
const MARKER: f32 = 16.;
/// Where a new passage note's card sits when `pdf_card_place` has no page to place it on: at its passage's left, this
/// many points below its last line.
const CARD_BELOW: f32 = 6.;
/// How far under the selection's last line its strip sits, in logical pixels.
const STRIP_GAP: f32 = 6.;

/// A passage's share of one page: the page (from 0), and the first and last glyph it covers there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Span {
    pub(crate) page: usize,
    pub(crate) first: usize,
    pub(crate) last: usize,
}

/// A page's glyphs, held to anchor a passage off the UI thread: a page's text read for the canvas, or the page drawn
/// one at a time.
enum Glyphs {
    Read(Arc<PageText>),
    Drawn(Arc<Vec<PageGlyph>>),
}

impl Glyphs {
    fn all(&self) -> &[PageGlyph] {
        match self {
            Glyphs::Read(text) => &text.glyphs,
            Glyphs::Drawn(glyphs) => glyphs,
        }
    }
}

/// What looking for a passage's words again answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Lookup {
    Found(Vec<Span>),
    /// Nowhere in the text: an orphan.
    Orphan,
    /// Not where it was: looked for anywhere once every page is indexed.
    Moved,
    /// Its pages are not indexed yet.
    Later,
}

/// One open PDF's passages as the view shows them.
#[derive(Default)]
pub(super) struct Passages {
    /// Where each passage is now, or None for an orphan. A passage not here is still being looked for.
    located: HashMap<NoteId, Option<Vec<Span>>>,
    /// Passages not where they were: looked for anywhere once every page is indexed.
    moved: HashSet<NoteId>,
    /// Every passage is placed (or an orphan): nothing to look for.
    settled: bool,
    /// How many pages were indexed when the passages were last looked for: more pages may place more.
    looked: Option<usize>,
    _looking: Option<Task<()>>,
    /// The colour H highlights in: the last one used.
    last: Hue,
    /// The passage whose popover shows (recolour, delete), the page (from 0) it was opened on, and where (window
    /// position).
    popover: Option<(NoteId, usize, Point<Pixels>)>,
    /// The passage note whose marker the pointer rests on: its words show beside it.
    hovered: Option<NoteId>,
    /// A highlight waits for selected pages that have left the text cache.
    pending_mark: Option<((Mark, Mark), Option<Hue>, bool)>,
}

impl Passages {
    pub(super) fn popover_page(&self) -> Option<usize> {
        self.spans(&self.popover.as_ref()?.0)?.first().map(|span| span.page)
    }

    pub(super) fn waiting_for(&self, selection: (Mark, Mark)) -> bool {
        self.pending_mark.is_some_and(|(marks, ..)| marks == selection)
    }

    /// Whether a passage's popover shows: Escape closes it.
    pub(super) fn open(&self) -> bool {
        self.popover.is_some()
    }

    /// The note `id` is gone (⌫, a card's menu, the Notes list): its popover closes and nothing of it is kept.
    pub(super) fn forget(&mut self, id: &NoteId) {
        if self.popover.as_ref().is_some_and(|(shown, ..)| shown == id) {
            self.popover = None;
        }
        if self.hovered.as_ref() == Some(id) {
            self.hovered = None;
        }
        self.located.remove(id);
        self.moved.remove(id);
    }

    /// Where the passage `id` is now: None while it is looked for or found nowhere.
    pub(super) fn spans(&self, id: &NoteId) -> Option<&[Span]> {
        self.located.get(id)?.as_deref()
    }
}

/// The spans of the selection from `a` to `b` (either order), `count` giving each page's glyphs.
pub(super) fn spans_of(a: Mark, b: Mark, count: impl Fn(usize) -> usize) -> Vec<Span> {
    let (from, to) = (a.min(b), a.max(b));
    (from.page..=to.page)
        .filter_map(|page| {
            let (first, last) = reader::span_on(from, to, page, count(page))?;
            Some(Span { page, first, last })
        })
        .collect()
}

/// A page as its document's text takes it: its text, and where a word the page before broke goes on.
fn leaf(index: Option<&PageIndex>) -> Leaf<'_> {
    Leaf {
        text: index.map(PageIndex::folded),
        lead: index.map_or(Lead::Unknown, PageIndex::lead),
    }
}

/// The anchor of the passage over `spans`, from the indexes of its pages and of the pages around (by page, from 0),
/// which give it its context. None for a passage without text.
pub(crate) fn anchor_of(spans: &[Span], indexes: &HashMap<usize, PageIndex>) -> Option<TextAnchor> {
    let (first, last) = (spans.first()?, spans.last()?);
    let pages = indexes.keys().copied().max().unwrap_or(0).max(last.page) + 1;
    let doc = DocText::joined((0..pages).map(|page| leaf(indexes.get(&page))));
    let starts = indexes.get(&first.page)?;
    let ends = indexes.get(&last.page)?;
    let (start, end) = if first.page == last.page {
        let range = starts.folded_range(first.first, first.last);
        (range.start, range.end)
    } else {
        let end = ends.folded_end(last.last);
        (
            starts.folded_start(first.first),
            ends.folded()[..end].trim_end_matches(' ').len(),
        )
    };
    doc.anchor((first.page + 1, start), (last.page + 1, end))
}

/// Look for `anchor`'s words over the pages indexed (`indexes`, from 0; None for a page not indexed yet). With `whole`,
/// every page's text joined, anywhere (`pdf_anchor::locate`); without it only where they were, once their pages are
/// indexed.
pub(super) fn find_again(anchor: &TextAnchor, indexes: &[Option<Arc<PageIndex>>], whole: Option<&DocText>) -> Lookup {
    let folded = |page: usize| {
        indexes
            .get(page)
            .and_then(|index| index.as_deref())
            .map(PageIndex::folded)
    };
    let partial;
    let (doc, located) = match whole {
        Some(doc) => match pdf_anchor::locate(anchor, doc) {
            Some(located) => (doc, located),
            None => return Lookup::Orphan,
        },
        None => {
            // Its first page, and the pages after it its words reach, as they were.
            let first = anchor.position.page.saturating_sub(1);
            let mut page = first;
            let mut reach = 0;
            loop {
                if page >= indexes.len() {
                    return Lookup::Moved;
                }
                let Some(text) = folded(page) else {
                    return Lookup::Later;
                };
                reach += if page == first {
                    text.len().saturating_sub(anchor.position.start)
                } else {
                    1 + text.len()
                };
                if reach >= anchor.quote.exact.len() {
                    break;
                }
                page += 1;
            }
            partial = DocText::joined((0..=page).map(|n| {
                if n < first {
                    Leaf::default()
                } else {
                    leaf(indexes.get(n).and_then(|index| index.as_deref()))
                }
            }));
            match pdf_anchor::locate(anchor, &partial) {
                Some(located) if located.found == Found::Position => (&partial, located),
                _ => return Lookup::Moved,
            }
        }
    };
    located_spans(indexes, doc, located)
}

fn located_spans(indexes: &[Option<Arc<PageIndex>>], doc: &DocText, located: pdf_anchor::Located) -> Lookup {
    let spans: Vec<Span> = doc
        .pages_of(&located)
        .into_iter()
        .filter_map(|(page, range)| {
            let index = indexes.get(page.checked_sub(1)?)?.as_ref()?;
            let (first, last) = index.glyphs_in(range)?;
            Some(Span {
                page: page - 1,
                first,
                last,
            })
        })
        .collect();
    if spans.is_empty() {
        Lookup::Orphan
    } else {
        Lookup::Found(spans)
    }
}

/// Look for each of `pending`'s passages (`find_again`): anywhere when every page is indexed (`complete`).
fn look_again(
    pending: Vec<(NoteId, TextAnchor)>,
    indexes: Vec<Option<Arc<PageIndex>>>,
    complete: bool,
    bytes: Arc<Vec<u8>>,
) -> Vec<(NoteId, Lookup, Option<(TextAnchor, TextAnchor)>)> {
    let mut draw = crate::pdf_find::draw_pages(bytes);
    let whole = complete.then(|| DocText::joined(indexes.iter().map(|index| leaf(index.as_deref()))));
    pending
        .into_iter()
        .map(|(id, anchor)| {
            let Some(doc) = whole.as_ref() else {
                return (id, find_again(&anchor, &indexes, None), None);
            };
            match crate::pdf_find::locate_saved(&anchor, doc, &indexes, &mut draw) {
                Some((hit, replacement)) => (
                    id,
                    located_spans(&indexes, doc, hit),
                    replacement.map(|new| (anchor, new)),
                ),
                None => (id, Lookup::Orphan, None),
            }
        })
        .collect()
}

/// A passage as it draws on one page: its colour, whether it is a highlight (no card), its line boxes there (glyph
/// units), and whether its first line is on this page.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Drawn {
    pub(super) id: NoteId,
    pub(super) hue: Hue,
    pub(super) highlight: bool,
    pub(super) lines: Vec<[f32; 4]>,
    pub(super) starts_here: bool,
}

/// The passages that draw on page `page` (from 0), whose glyphs are `glyphs`, oldest first.
pub(super) fn drawn_on(
    notes: &Notes,
    passages: &Passages,
    page: usize,
    glyphs: &[PageGlyph],
    blocks: Option<&crate::pdf_blocks::Blocks>,
) -> Vec<Drawn> {
    if glyphs.is_empty() {
        return Vec::new();
    }
    let last = glyphs.len() - 1;
    notes
        .all()
        .iter()
        .filter(|note| matches!(note.kind, Kind::Passage(_)))
        .filter_map(|note| {
            let spans = passages.spans(&note.id)?;
            let span = spans.iter().find(|span| span.page == page)?;
            let starts_here = spans.first()?.page == page;
            let ends_here = spans.last()?.page == page;
            Some(Drawn {
                id: note.id.clone(),
                hue: note.hue,
                highlight: note.is_highlight(),
                lines: match blocks {
                    Some(blocks) => {
                        // Only actual endpoints can include an aside at a page boundary.
                        let runs = blocks.runs(
                            starts_here.then_some(span.first),
                            ends_here.then_some(span.last),
                            glyphs.len(),
                        );
                        crate::pdf_blocks::boxes(glyphs, runs)
                    }
                    None => reader::line_boxes(glyphs, span.first.min(last), span.last.min(last)),
                },
                starts_here,
            })
        })
        .collect()
}

/// A note colour as it draws: highlights, markers, swatches and the Notes list's dots.
pub(super) fn hue_colour(hue: Hue) -> Hsla {
    rgb(hue.rgb()).into()
}

fn note_id(prefix: &str, id: &NoteId) -> ElementId {
    ElementId::Name(format!("{prefix}-{}", id.0).into())
}

/// The glyphs of page `page` (from 0) as the view has them: on the canvas in points, one page at a time in the drawn
/// page's pixels (the page shown only). None while its text has not come.
pub(super) fn glyphs_of(pdf: &PdfPages, page: usize) -> Option<&[PageGlyph]> {
    if pdf.mode == ReadMode::OnePage {
        (page + 1 == pdf.page && !pdf.glyphs.is_empty()).then_some(pdf.glyphs.as_slice())
    } else {
        Some(pdf.canvas.as_ref()?.texts.get(&page)?.glyphs.as_slice())
    }
}

pub(super) fn blocks_of(pdf: &PdfPages, page: usize) -> Option<&crate::pdf_blocks::Blocks> {
    if pdf.mode == ReadMode::OnePage {
        (page + 1 == pdf.page && !pdf.blocks.is_empty()).then_some(&pdf.blocks)
    } else {
        Some(&pdf.canvas.as_ref()?.texts.get(&page)?.blocks)
    }
}

/// How many of `glyphs_of`'s units make a point on page `page` (from 0): 1 on the canvas, one page at a time the scale
/// the page is drawn at.
pub(super) fn units_per_point(pdf: &PdfPages, page: usize) -> Option<f32> {
    if pdf.mode != ReadMode::OnePage {
        return Some(1.);
    }
    let (sheets, _) = pdf.drawn.as_ref()?;
    let sheet = sheets.iter().find(|sheet| sheet.page == page + 1)?;
    Some(sheet.scale)
}

/// The size in points of page `page` (from 0), as the view has it.
pub(super) fn page_size(pdf: &PdfPages, page: usize) -> Option<[f32; 2]> {
    if pdf.mode == ReadMode::OnePage {
        let (sheets, _) = pdf.drawn.as_ref()?;
        let sheet = sheets.iter().find(|sheet| sheet.page == page + 1)?;
        (sheet.scale > 0.).then(|| [sheet.size.0 / sheet.scale, sheet.size.1 / sheet.scale])
    } else {
        pdf.canvas.as_ref()?.page_size(page)
    }
}

/// The offset from its first line's top left for the card of a passage on page `page` (from 0) whose first line is the
/// box `top` and whose lines end at `bottom` (in `glyphs_of`'s units): where `pdf_card_place` finds it covers the least
/// text. Under its lines (`CARD_BELOW`) while the page's size or text is not known. Only for a card being given; a card
/// that has an offset keeps it.
fn new_card_offset(pdf: &PdfPages, page: usize, top: [f32; 4], bottom: f32) -> [f32; 2] {
    let below = |unit: f32| [0., (bottom - top[1]) / unit + CARD_BELOW];
    let (Some(glyphs), Some(unit), Some(size)) =
        (glyphs_of(pdf, page), units_per_point(pdf, page), page_size(pdf, page))
    else {
        return below(units_per_point(pdf, page).unwrap_or(1.));
    };
    let points = |rect: [f32; 4]| rect.map(|side| side / unit);
    let glyphs: Vec<[f32; 4]> = glyphs.iter().map(|glyph| points(glyph.rect)).collect();
    // The outer margin is the right one of a book's left-hand pages, as the flags have it (`paint`).
    let around = pdf_card_place::Around {
        first: points(top),
        bottom: bottom / unit,
        glyphs: &glyphs,
        page: size,
        outer_right: pdf.mode == ReadMode::Book && page.is_multiple_of(2),
    };
    pdf_card_place::offset(&around, CARD_SIZE)
}

/// The selection on the page shown and the button up, in reading order: on the canvas from page to page, one page at a
/// time on its page.
fn selection_of(pdf: &PdfPages) -> Option<(Mark, Mark)> {
    let (a, b) = if pdf.mode == ReadMode::OnePage {
        let (a, b) = pdf.selection.filter(|(a, b)| !pdf.selecting && a != b)?;
        let page = pdf.page.checked_sub(1)?;
        (Mark { page, glyph: a }, Mark { page, glyph: b })
    } else {
        let canvas = pdf.canvas.as_ref()?;
        canvas.selection.filter(|_| canvas.has_selection())?
    };
    Some(crate::pdf_blocks::ordered(a, b, |page| blocks_of(pdf, page)))
}

/// Where the card of the passage note `note` sits now: its top left, in points on the page of the passage's first line
/// as it is found now (`Passages::spans`), at the card's offset from that line. Before the passage is found (or when it
/// is found nowhere), from where it was marked (`Passage::at`). None for a note that is not a passage with a card, and
/// while the page it is found on has no text read (its line is not known yet). Every place a passage's card is drawn or
/// placed starts here, so it moves with its passage when the passage is found elsewhere.
pub(super) fn card_at(pdf: &PdfPages, note: &Note) -> Option<PagePoint> {
    let (Kind::Passage(passage), Some(card)) = (&note.kind, &note.card) else {
        return None;
    };
    let line = match pdf.notes.passages.spans(&note.id) {
        Some(spans) => {
            let first = spans.first()?;
            let line = *reader::line_boxes(glyphs_of(pdf, first.page)?, first.first, first.last).first()?;
            let unit = units_per_point(pdf, first.page)?;
            PagePoint::new(first.page + 1, line[0] / unit, line[1] / unit)
        }
        None => passage.at,
    };
    Some(PagePoint::new(
        line.page,
        line.x + card.offset[0],
        line.y + card.offset[1],
    ))
}

/// Page `place`, in any layout: each passage's tint or underline (`marks.under`); its flag or marker in the outer
/// margin, a passage note's card, the popover of a passage clicked here, and the strip under the selection if it ends
/// on this page (`marks.over`).
pub(super) fn paint(pdf: &PdfPages, place: PagePlace, marks: &mut PageMarks, cx: &mut Context<FileView>) {
    let (Some(notes), Some(glyphs)) = (pdf.notes.notes.as_ref(), glyphs_of(pdf, place.page)) else {
        return;
    };
    // Glyph units to the view: points placed on the canvas, or a drawn page's pixels where it sits.
    let one_page = pdf.mode == ReadMode::OnePage;
    let to_view = |[left, top, right, bottom]: [f32; 4]| {
        if one_page {
            let [x, y] = place.origin;
            [left + x, top + y, right + x, bottom + y]
        } else {
            place.rect([left, top, right, bottom])
        }
    };
    let palette = cx.global::<crate::pages::Theme>().0;
    let passages = &pdf.notes.passages;
    let drawn = drawn_on(notes, passages, place.page, glyphs, blocks_of(pdf, place.page));
    if !drawn.is_empty() {
        // The text's column, for the flags in the margin beside it: the outer margin, the right one of a book's right
        // pages (the first, then every odd page).
        let (left, right) = glyphs.iter().fold((f32::MAX, f32::MIN), |(left, right), glyph| {
            (left.min(glyph.rect[0]), right.max(glyph.rect[2]))
        });
        let outer_right = pdf.mode == ReadMode::Book && place.page.is_multiple_of(2);
        let [left, _, right, _] = to_view([left, 0., right, 0.]);
        for passage in drawn {
            let Some(note) = notes.get(&passage.id) else {
                continue;
            };
            let colour = hue_colour(passage.hue);
            for line in &passage.lines {
                let [l, t, r, b] = to_view(*line);
                marks.under.push(if passage.highlight {
                    let tint = Hsla {
                        a: HIGHLIGHT_ALPHA,
                        ..colour
                    };
                    div()
                        .absolute()
                        .left(px(l))
                        .top(px(t))
                        .w(px(r - l))
                        .h(px(b - t))
                        .bg(tint)
                        .into_any_element()
                } else {
                    div()
                        .absolute()
                        .left(px(l))
                        .top(px(b - UNDERLINE / 2.))
                        .w(px(r - l))
                        .h(px(UNDERLINE))
                        .bg(colour)
                        .into_any_element()
                });
            }
            let Some(first) = passage.lines.first().filter(|_| passage.starts_here) else {
                continue;
            };
            let [_, top, _, bottom] = to_view(*first);
            let middle = (top + bottom) / 2.;
            let wide = if passage.highlight { FLAG.0 } else { MARKER };
            let x = if outer_right {
                right + FLAG_GAP
            } else {
                left - FLAG_GAP - wide
            };
            marks
                .over
                .push(flag(pdf, note, place.page, [x, middle], passages, palette, cx));
            // Its card, at its offset from the passage where it is found now; while it is lifted, its outline there
            // (`pdf_cards::card`, as for a card stuck on a page).
            if let Some(at) = card_at(pdf, note).filter(|at| at.page == place.file_page()) {
                marks
                    .over
                    .extend(super::pdf_cards::card(pdf, note, place, [at.x, at.y], cx));
            }
        }
    }
    if let Some(strip) = selection_strip(pdf, place.page, glyphs, to_view, palette, cx) {
        marks.over.push(strip);
    }
    if passages.popover.as_ref().is_some_and(|popover| popover.1 == place.page) {
        marks.over.extend(popover(pdf, cx));
    }
}

/// A passage's flag in the margin of page `on` (from 0), its middle at `at`: a highlight's line flag, or a passage
/// note's marker, which shows its words while the pointer rests on it. A click opens its popover.
fn flag(
    pdf: &PdfPages,
    note: &Note,
    on: usize,
    [x, middle]: [f32; 2],
    passages: &Passages,
    palette: Palette,
    cx: &mut Context<FileView>,
) -> AnyElement {
    let id = note.id.clone();
    let page = note.page().map_or_else(String::new, |page| pdf.page_name(page));
    let open = {
        let id = id.clone();
        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
            this.open_passage_popover(id.clone(), on, event.position, cx);
            cx.stop_propagation();
        })
    };
    if note.is_highlight() {
        return div()
            .id(note_id("pdf-passage-flag", &id))
            .absolute()
            .left(px(x))
            .top(px(middle - FLAG.1 / 2.))
            .w(px(FLAG.0))
            .h(px(FLAG.1))
            .rounded(px(2.))
            .bg(hue_colour(note.hue))
            .cursor_pointer()
            .role(accesskit::Role::Button)
            .aria_label(format!("Highlight on page {page}"))
            .on_mouse_down(MouseButton::Left, open)
            .into_any_element();
    }
    let words = note.card.as_ref().map_or_else(String::new, |card| card.text.clone());
    let hovered = passages.hovered.as_ref() == Some(&id);
    let hover = {
        let id = id.clone();
        cx.listener(move |this, over: &bool, _, cx| this.hover_marker(&id, *over, cx))
    };
    let shown = hovered.then(|| {
        div().absolute().left(px(MARKER + 6.)).top_0().child(
            deferred(
                anchored().snap_to_window_with_margin(px(8.)).child(
                    div()
                        .id(note_id("pdf-passage-words", &id))
                        .max_w(px(280.))
                        .px(px(10.))
                        .py(px(6.))
                        .rounded(px(8.))
                        .floating_ground(8., palette.menu, false, &palette)
                        .border_1()
                        .border_color(palette.border)
                        .text_size(px(12.))
                        .line_height(px(17.))
                        .text_color(palette.foreground)
                        .child(if words.trim().is_empty() {
                            "No words yet".to_owned()
                        } else {
                            words.clone()
                        }),
                ),
            )
            .with_priority(1),
        )
    });
    div()
        .id(note_id("pdf-passage-marker", &id))
        .absolute()
        .left(px(x))
        .top(px(middle - MARKER / 2.))
        .size(px(MARKER))
        .rounded(px(3.))
        .bg(hue_colour(note.hue))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .role(accesskit::Role::Button)
        .aria_label(format!("Note on page {page}: {words}"))
        .child(
            gpui_kit::component::Icon::new(Lucide::MessageSquare)
                .size(px(10.))
                .text_color(rgb(CARD_INK)),
        )
        .children(shown)
        .on_hover(hover)
        .on_mouse_down(MouseButton::Left, open)
        .into_any_element()
}

/// The five colours, each with its key, chosen with `pick`; `chosen` is ringed.
fn hue_dots(
    prefix: &'static str,
    chosen: Option<Hue>,
    palette: Palette,
    cx: &mut Context<FileView>,
    pick: impl Fn(&mut FileView, Hue, &mut Window, &mut Context<FileView>) + Clone + 'static,
) -> Vec<Stateful<Div>> {
    Hue::ALL
        .into_iter()
        .zip(HUE_KEYS)
        .enumerate()
        .map(|(n, (hue, keys))| {
            let pick = pick.clone();
            div()
                .id((prefix, n))
                .debug_selector(move || format!("{prefix}-{n}"))
                .size(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .hover(|style| style.bg(palette.hover))
                .when(chosen == Some(hue), |dot| {
                    dot.border_1().border_color(palette.foreground)
                })
                .child(div().size(px(12.)).rounded_full().bg(hue_colour(hue)))
                .tip_icon_keys(hue.name(), keys)
                .on_click(cx.listener(move |this, _, window, cx| pick(this, hue, window, cx)))
        })
        .collect()
}

/// A text button: its words are its accessible name.
fn text_button(id: &'static str, words: &'static str, palette: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .h(px(22.))
        .px(px(8.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .text_size(px(12.))
        .text_color(palette.foreground)
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .aria_label(words)
        .child(words)
}

fn divider(palette: Palette) -> Div {
    div().w(px(1.)).h(px(16.)).mx(px(2.)).bg(palette.border)
}

/// The strip under the selection's last line, when the selection ends on page `page` (from 0, its glyphs `glyphs`,
/// placed in the view by `to_view`) and the button is up: the five colours and Add note.
fn selection_strip(
    pdf: &PdfPages,
    page: usize,
    glyphs: &[PageGlyph],
    to_view: impl Fn([f32; 4]) -> [f32; 4],
    palette: Palette,
    cx: &mut Context<FileView>,
) -> Option<AnyElement> {
    let (from, to) = selection_of(pdf)?;
    if to.page != page {
        return None;
    }
    let runs = crate::pdf_blocks::runs_on(from, to, page, glyphs.len(), blocks_of(pdf, page));
    let &(first, last) = runs.last()?;
    let line = *reader::line_boxes(glyphs, first, last).last()?;
    let [left, _, _, bottom] = to_view(line);
    let highlight = |this: &mut FileView, hue: Hue, window: &mut Window, cx: &mut Context<FileView>| {
        this.highlight_selection(Some(hue), false, window, cx);
    };
    Some(
        h_flex()
            .id("pdf-passage-strip")
            .debug_selector(|| "pdf-passage-strip".into())
            .absolute()
            .left(px(left))
            .top(px(bottom + STRIP_GAP))
            .h(px(30.))
            .px(px(4.))
            .gap(px(2.))
            .rounded(px(8.))
            .floating_ground(8., palette.menu, false, &palette)
            .border_1()
            .border_color(palette.border)
            .occlude()
            .children(hue_dots("pdf-passage-strip-hue", None, palette, cx, highlight))
            .child(divider(palette))
            .child(
                text_button("pdf-passage-strip-note", "Add note", palette).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.highlight_selection(None, true, window, cx);
                    },
                )),
            )
            .into_any_element(),
    )
}

/// The right-click menu's rows over a selection: the five colours, and Add note.
pub(super) fn menu_rows(palette: Palette, cx: &mut Context<FileView>) -> Div {
    let highlight = |this: &mut FileView, hue: Hue, window: &mut Window, cx: &mut Context<FileView>| {
        this.highlight_selection(Some(hue), false, window, cx);
    };
    v_flex()
        .child(div().h(px(1.)).my(px(4.)).bg(palette.border))
        .child(
            h_flex()
                .px(px(4.))
                .gap(px(4.))
                .children(hue_dots("pdf-menu-hue", None, palette, cx, highlight)),
        )
        .child(
            h_flex()
                .id("pdf-menu-note")
                .debug_selector(|| "pdf-menu-note".into())
                .h(px(28.))
                .px(px(8.))
                .rounded(px(6.))
                .text_size(px(13.))
                .text_color(palette.foreground)
                .cursor_pointer()
                .hover(|style| crate::ui::menu::menu_item_hover(style, palette))
                .child("Add note")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.highlight_selection(None, true, window, cx);
                })),
        )
}

/// The popover of the passage clicked, where it was clicked: its colour among the five, Add note for a highlight, and
/// Delete.
fn popover(pdf: &PdfPages, cx: &mut Context<FileView>) -> Option<AnyElement> {
    let (id, _, at) = pdf.notes.passages.popover.clone()?;
    let note = pdf.notes.notes.as_ref()?.get(&id)?;
    let palette = cx.global::<crate::pages::Theme>().0;
    let recolour = {
        let id = id.clone();
        move |this: &mut FileView, hue: Hue, _: &mut Window, cx: &mut Context<FileView>| {
            this.recolour_passage(&id, hue, cx);
        }
    };
    let note_button = note.is_highlight().then(|| {
        let id = id.clone();
        text_button("pdf-passage-add-note", "Add note", palette).on_click(cx.listener(move |this, _, window, cx| {
            this.edit_passage_note(id.clone(), window, cx);
        }))
    });
    let label = if note.is_highlight() {
        "Delete highlight"
    } else {
        "Delete note"
    };
    let delete = icon_button("pdf-passage-delete", Lucide::Trash, palette)
        .tip_icon(label)
        .on_click(cx.listener(move |this, _, window, cx| this.delete_passage(&id, window, cx)));
    Some(
        deferred(
            anchored().position(at).snap_to_window_with_margin(px(8.)).child(
                h_flex()
                    .id("pdf-passage-popover")
                    .debug_selector(|| "pdf-passage-popover".into())
                    .h(px(34.))
                    .px(px(4.))
                    .gap(px(2.))
                    .rounded(px(10.))
                    .floating_ground(10., palette.menu, false, &palette)
                    .border_1()
                    .border_color(palette.border)
                    .shadow(palette.pop_shadow(palette.pop_ring()))
                    .occlude()
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        this.close_passage_popover(cx);
                    }))
                    .children(hue_dots("pdf-passage-hue", Some(note.hue), palette, cx, recolour))
                    .child(divider(palette))
                    .children(note_button)
                    .child(delete),
            ),
        )
        .with_priority(2)
        .into_any_element(),
    )
}

/// 1 to 5 and H on the page.
pub(super) fn with_passage_keys<E: InteractiveElement>(element: E, cx: &mut Context<FileView>) -> E {
    element
        .on_action(
            cx.listener(|this, _: &HighlightPdfApricot, window, cx| this.passage_key(Some(Hue::Apricot), window, cx)),
        )
        .on_action(cx.listener(|this, _: &HighlightPdfIce, window, cx| this.passage_key(Some(Hue::Ice), window, cx)))
        .on_action(cx.listener(|this, _: &HighlightPdfMint, window, cx| this.passage_key(Some(Hue::Mint), window, cx)))
        .on_action(cx.listener(|this, _: &HighlightPdfIris, window, cx| this.passage_key(Some(Hue::Iris), window, cx)))
        .on_action(
            cx.listener(|this, _: &HighlightPdfOrchid, window, cx| this.passage_key(Some(Hue::Orchid), window, cx)),
        )
        .on_action(cx.listener(|this, _: &HighlightPdf, window, cx| this.passage_key(None, window, cx)))
}

impl FileView {
    /// Before painting, until every passage is placed: look for the passages loaded with the PDF, off the UI thread,
    /// over the find index (made for them if find has not made it), each time more of it is indexed.
    pub(super) fn keep_passages_found(&mut self, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let Some(notes) = pdf.notes.notes.as_ref() else {
            return;
        };
        let passages = &mut pdf.notes.passages;
        if passages.settled || passages._looking.is_some() {
            return;
        }
        let unplaced = notes
            .all()
            .iter()
            .any(|note| matches!(note.kind, Kind::Passage(_)) && !passages.located.contains_key(&note.id));
        if !unplaced {
            passages.settled = true;
            return;
        }
        self.index_pdf(cx);
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let find = &pdf.find.find;
        let (pages, complete, indexed) = (find.pages(), find.complete(), find.indexed_pages());
        let passages = &mut pdf.notes.passages;
        let Some(notes) = pdf.notes.notes.as_ref().filter(|_| pages > 0) else {
            return;
        };
        if passages.looked == Some(indexed) {
            return;
        }
        let pending: Vec<(NoteId, TextAnchor)> = notes
            .all()
            .iter()
            .filter_map(|note| match &note.kind {
                Kind::Passage(passage)
                    if !passages.located.contains_key(&note.id)
                        && (complete || !passages.moved.contains(&note.id))
                        && (complete || find.index(passage.anchor.position.page.saturating_sub(1)).is_some()) =>
                {
                    Some((note.id.clone(), passage.anchor.clone()))
                }
                _ => None,
            })
            .collect();
        if pending.is_empty() {
            return;
        }
        passages.looked = Some(indexed);
        let indexes: Vec<Option<Arc<PageIndex>>> = (0..pages).map(|page| find.index(page).cloned()).collect();
        let read = Arc::as_ptr(&pdf.bytes) as usize;
        let bytes = pdf.bytes.clone();
        let look = cx
            .background_executor()
            .spawn(async move { look_again(pending, indexes, complete, bytes) });
        passages._looking = Some(cx.spawn(async move |this, cx| {
            let found = look.await;
            let _ = this.update(cx, |this, cx| {
                let Some(pdf) = this.pdf_mut().filter(|pdf| Arc::as_ptr(&pdf.bytes) as usize == read) else {
                    return;
                };
                let passages = &mut pdf.notes.passages;
                passages._looking = None;
                let mut placed = false;
                for (id, lookup, replacement) in found {
                    match lookup {
                        Lookup::Found(spans) => {
                            if let Some((old, new)) = replacement
                                && let Some(notes) = pdf.notes.notes.as_mut()
                            {
                                notes.refresh_anchor(&id, &old, new);
                            }
                            passages.located.insert(id, Some(spans));
                            placed = true;
                        }
                        Lookup::Orphan => {
                            passages.located.insert(id, None);
                        }
                        Lookup::Moved => {
                            passages.moved.insert(id);
                        }
                        Lookup::Later => {}
                    }
                }
                if placed {
                    cx.notify();
                }
            });
        }));
    }

    pub(super) fn resume_highlight(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else { return };
        let Some((marks, hue, note)) = pdf.notes.passages.pending_mark.take() else {
            return;
        };
        let Some(canvas) = pdf.canvas.as_ref().filter(|canvas| canvas.selection == Some(marks)) else {
            return;
        };
        if canvas
            .selection_pages(marks.0, marks.1)
            .all(|page| canvas.texts.contains_key(&page))
        {
            self.highlight_selection(hue, note, window, cx);
        } else {
            pdf.notes.passages.pending_mark = Some((marks, hue, note));
        }
    }

    /// Highlight the selection in `hue` (the last one used when None), with a card to type on when `note`: its anchor
    /// is made off the UI thread, and the note added once it is. The selection clears. The same passage marked again
    /// takes the colour (and the card) rather than a second mark. Answers whether there was a selection to mark.
    pub(super) fn highlight_selection(
        &mut self,
        hue: Option<Hue>,
        note: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(pdf) = self.pdf_mut().filter(|pdf| pdf.notes.notes.is_some()) else {
            return false;
        };
        let read = Arc::as_ptr(&pdf.bytes) as usize;
        let Some((a, b)) = selection_of(pdf) else {
            return false;
        };
        let one_page = pdf.mode == ReadMode::OnePage;
        let text = if one_page {
            pdf.selected_text()
        } else {
            let Some(canvas) = pdf.canvas.as_mut() else {
                return false;
            };
            match canvas.selected_text() {
                Some(Ok((text, _))) => Some(text),
                // A page it needs has no text yet: asked for, to mark once it has.
                Some(Err(missing)) => {
                    pdf.notes.passages.pending_mark = canvas.selection.map(|marks| (marks, hue, note));
                    for page in missing {
                        canvas.engine.text(page);
                    }
                    return true;
                }
                None => None,
            }
        };
        let Some(text) = text else {
            return false;
        };
        let spans = spans_of(a, b, |page| glyphs_of(pdf, page).map_or(0, <[PageGlyph]>::len));
        let (Some(first), Some(last)) = (spans.first().copied(), spans.last().copied()) else {
            return false;
        };
        let lines = |span: Span| {
            glyphs_of(pdf, span.page)
                .map(|glyphs| reader::line_boxes(glyphs, span.first, span.last))
                .unwrap_or_default()
        };
        let (Some(top), Some(unit)) = (lines(first).first().copied(), units_per_point(pdf, first.page)) else {
            return false;
        };
        let bottom = match lines(last).last() {
            Some(line) if last.page == first.page => line[3],
            _ => top[3],
        };
        let at = PagePoint::new(first.page + 1, top[0] / unit, top[1] / unit);
        let card = note.then(|| Card {
            offset: new_card_offset(pdf, first.page, top, bottom),
            ..Card::default()
        });
        // Its pages and the ones either side, whose words give it its context: one page at a time, its page alone.
        let pages: Vec<(usize, Glyphs)> = if one_page {
            pdf.selection = None;
            vec![(first.page, Glyphs::Drawn(pdf.glyphs.clone()))]
        } else {
            let Some(canvas) = pdf.canvas.as_mut() else {
                return false;
            };
            canvas.selection = None;
            (first.page.saturating_sub(1)..=last.page + 1)
                .filter_map(|page| Some((page, Glyphs::Read(canvas.texts.get(&page)?.clone()))))
                .collect()
        };
        pdf.menu = None;
        let passages = &mut pdf.notes.passages;
        let hue = hue.unwrap_or(passages.last);
        passages.last = hue;
        let again = passages
            .located
            .iter()
            .find(|(_, located)| located.as_deref() == Some(spans.as_slice()))
            .map(|(id, _)| id.clone());
        if let Some(id) = again
            && let Some(notes) = pdf.notes.notes.as_mut()
            && notes.get(&id).is_some()
        {
            let _ = notes.update(&id, |kept| {
                kept.hue = hue;
                if kept.card.is_none() {
                    kept.card = card;
                }
            });
            self.notes_changed(cx);
            if note {
                self.edit_passage_note(id, window, cx);
            }
            return true;
        }
        let marked = spans.clone();
        let make = cx.background_executor().spawn(async move {
            let indexes: HashMap<usize, PageIndex> = pages
                .iter()
                .map(|(page, glyphs)| (*page, PageIndex::of(glyphs.all())))
                .collect();
            anchor_of(&marked, &indexes)
        });
        cx.spawn_in(window, async move |this, cx| {
            let Some(anchor) = make.await else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(pdf) = this.pdf_mut().filter(|pdf| Arc::as_ptr(&pdf.bytes) as usize == read) else {
                    return;
                };
                let Some(notes) = pdf.notes.notes.as_mut() else {
                    return;
                };
                let added = Note::new(Kind::Passage(Passage { anchor, at, text }), hue, card);
                let id = added.id.clone();
                if notes.add(added).is_err() {
                    return;
                }
                pdf.notes.passages.located.insert(id.clone(), Some(spans));
                this.notes_changed(cx);
                if note {
                    this.edit_passage_note(id, window, cx);
                }
            });
        })
        .detach();
        cx.notify();
        true
    }

    /// 1 to 5 (`hue`) and H (None): highlight the selection; with no text selected, 1 to 5 recolour the passage whose
    /// popover shows, else the note selected (a card, or a highlight). Else the key goes on.
    fn passage_key(&mut self, hue: Option<Hue>, window: &mut Window, cx: &mut Context<Self>) {
        if self.highlight_selection(hue, false, window, cx) {
            return;
        }
        let target = self.pdf_mut().and_then(|pdf| {
            let shown = pdf.notes.passages.popover.as_ref().map(|(id, ..)| id.clone());
            shown.or_else(|| pdf.notes.selected.clone())
        });
        match (hue, target) {
            (Some(hue), Some(id)) => self.recolour_passage(&id, hue, cx),
            _ => cx.propagate(),
        }
    }

    /// A click (no drag) at point `(x, y)` of page `page` (from 0), in its glyphs' units (`glyphs_of`), at window
    /// position `position`: on a passage's line, its popover opens there. Answers whether it did.
    pub(super) fn click_passage(
        &mut self,
        page: usize,
        (x, y): (f32, f32),
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(pdf) = self.pdf_mut() else {
            return false;
        };
        let (Some(notes), Some(glyphs)) = (pdf.notes.notes.as_ref(), glyphs_of(pdf, page)) else {
            return false;
        };
        // The newest on top.
        let hit = drawn_on(notes, &pdf.notes.passages, page, glyphs, blocks_of(pdf, page))
            .into_iter()
            .rev()
            .find(|drawn| {
                drawn
                    .lines
                    .iter()
                    .any(|line| x >= line[0] && x <= line[2] && y >= line[1] && y <= line[3])
            });
        match hit {
            Some(drawn) => {
                self.open_passage_popover(drawn.id, page, position, cx);
                true
            }
            None => false,
        }
    }

    /// Open the popover of the passage `id`, clicked on page `page` (from 0) at window position `position`: it is the
    /// note selected, so ⌫ deletes it and Enter types on its card.
    fn open_passage_popover(&mut self, id: NoteId, page: usize, position: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(pdf) = self.pdf_mut() {
            pdf.notes.selected = Some(id.clone());
            pdf.notes.passages.popover = Some((id, page, position));
            pdf.notes.passages.hovered = None;
            cx.notify();
        }
    }

    /// Close the popover of a passage (Escape, a press outside it): the passage is let go too, if it was the note
    /// selected. Answers whether one showed.
    pub(super) fn close_passage_popover(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(pdf) = self.pdf_mut() else {
            return false;
        };
        let Some((id, ..)) = pdf.notes.passages.popover.take() else {
            return false;
        };
        if pdf.notes.selected.as_ref() == Some(&id) {
            pdf.notes.selected = None;
        }
        cx.notify();
        true
    }

    /// Give the passage `id` the colour `hue`, the last one used from now on.
    pub(super) fn recolour_passage(&mut self, id: &NoteId, hue: Hue, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        pdf.notes.passages.last = hue;
        self.recolour_note(id, hue, cx);
    }

    /// Delete the passage `id`, highlight or note, and close its popover.
    pub(super) fn delete_passage(&mut self, id: &NoteId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        pdf.notes.passages.popover = None;
        pdf.notes.passages.located.remove(id);
        self.delete_note(id, window, cx);
    }

    /// The pointer came onto (`over`) or left the marker of the passage note `id`.
    fn hover_marker(&mut self, id: &NoteId, over: bool, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let hovered = &mut pdf.notes.passages.hovered;
        if over {
            *hovered = Some(id.clone());
        } else if hovered.as_ref() == Some(id) {
            *hovered = None;
        } else {
            return;
        }
        cx.notify();
    }

    /// Type the words of the passage `id` on its note card (`pdf_cards.rs`), giving it a card under its lines if it is a
    /// highlight.
    pub(super) fn edit_passage_note(&mut self, id: NoteId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        // The offset of a card the passage is given now: where it covers the least text near its lines.
        let offset = pdf
            .notes
            .passages
            .spans(&id)
            .and_then(|spans| {
                let first = spans.first()?;
                let glyphs = glyphs_of(pdf, first.page)?;
                let lines = reader::line_boxes(glyphs, first.first, first.last);
                Some(new_card_offset(pdf, first.page, *lines.first()?, lines.last()?[3]))
            })
            .unwrap_or([0., CARD_BELOW]);
        pdf.notes.passages.popover = None;
        let Some(notes) = pdf.notes.notes.as_mut() else {
            return;
        };
        if notes.get(&id).is_some_and(|kept| kept.card.is_none()) {
            let _ = notes.update(&id, |kept| {
                kept.card = Some(Card {
                    offset,
                    ..Card::default()
                })
            });
            self.notes_changed(cx);
        }
        self.start_editing(&id, window, cx);
    }

    /// Typing ended on the card of the note `id` (`FileView::stop_editing`): a passage's card left without words or
    /// ink is taken off, and the passage is a highlight again (one system).
    pub(super) fn passage_card_left(&mut self, id: &NoteId, cx: &mut Context<Self>) {
        let Some(notes) = self.pdf_mut().and_then(|pdf| pdf.notes.notes.as_mut()) else {
            return;
        };
        let empty = notes.get(id).is_some_and(|kept| {
            matches!(kept.kind, Kind::Passage(_))
                && kept
                    .card
                    .as_ref()
                    .is_some_and(|card| card.text.trim().is_empty() && card.ink.strokes.is_empty())
        });
        if empty && matches!(notes.update(id, |kept| kept.card = None), Ok(true)) {
            self.notes_changed(cx);
        }
    }
}

#[cfg(test)]
#[path = "pdf_passages_tests.rs"]
mod tests;
