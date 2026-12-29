//! Bring in the highlights and notes other apps made on a PDF (Preview, Acrobat, a browser…), as notes of the reader's
//! own. The PDF is never changed: they are copied into the notes kept beside it (`pdf_notes.rs`), once the person says so.
//!
//! What is another app's: a top-level annotation without the reader's private entry (`/NexusNote`, which every mark the
//! reader writes carries; `pdf_notes::to_annotations`). A Highlight or Underline with `/QuadPoints` becomes a passage
//! note: the words under its boxes are found by hit-testing them against the page's glyphs, and anchored as any passage
//! is (`file_view::anchor_of`). A FreeText becomes a card at its box, a Text icon a card at the icon (a desk note when
//! the icon lies off its page), an Ink stroke ink on the page. The colour goes to the nearest of the five hues, and
//! `/Contents` become the words of a card. Squares, circles, lines, stamps and the rest are counted, not imported.
//!
//! A mark with no `/NM` gets a stable id from its page, box and type (`stable_id`), so reading the same PDF twice gives
//! the same ids. Marks already brought in, or put away since, are not offered again (`Memory`, kept per PDF by the hash of
//! its bytes), and neither is the offer once the person said "Not now".
//!
//! Reading and finding words take a while on a big book: call `scan` and `bring_in` off the UI thread.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::file_view::{Span, anchor_of};
use crate::pdf::PageGlyph;
use crate::pdf_engine::{Done, Engine, PageText};
use crate::pdf_export::read_marks;
use crate::pdf_find::PageIndex;
use crate::pdf_notes::{
    Annotation, CARD_SIZE, Card, DeskSpot, Hue, Ink, Kind, MOST_NOTES, Note, NoteId, NotesKey, PEN_WIDTH, PagePoint,
    Passage, Subtype, now, snap, xxh64,
};
use crate::reader;

/// How far under a passage's last line its card sits, in points (as a card made by hand).
const CARD_BELOW: f32 = 6.;
/// A card made from another app's box is never smaller than this, in points. PROVISIONAL.
const SMALLEST_CARD: [f32; 2] = [48., 32.];
/// Where the first desk note from another app lies, in logical pixels, and the step to the next, which wraps after
/// `DESK_STEPS`. PROVISIONAL.
const DESK_FIRST: [f32; 2] = [24., 24.];
const DESK_STEP: f32 = 18.;
const DESK_STEPS: usize = 8;

/// The marks other apps made on a PDF, ready to offer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scan {
    /// Each a top-level annotation of another app that can become a note, its name its stable id.
    pub marks: Vec<Annotation>,
    /// How many marks are left as they are: of a kind notes never use, or with nothing to bring (an empty note, a
    /// highlight with no boxes).
    pub other: usize,
}

/// The id a mark of another app gets: its own `/NM` when it has one, else a hash of its page, box and type, the same on
/// every machine and build.
pub fn stable_id(mark: &Annotation) -> String {
    let name = mark.name.trim();
    if !name.is_empty() {
        return name.to_owned();
    }
    let [left, top, right, bottom] = mark.rect.map(|side| (snap(side) * 64.).round() as i64);
    let key = format!("{}:{left}:{top}:{right}:{bottom}:{}", mark.page, mark.subtype.name());
    format!("other-app-{:016x}", xxh64(key.as_bytes(), 0))
}

/// The marks of other apps in the PDF `bytes`. Reads the whole file: off the UI thread.
pub fn scan(bytes: &[u8]) -> Result<Scan, String> {
    let (annotations, mut other) =
        std::panic::catch_unwind(|| read_marks(bytes)).unwrap_or_else(|_| Err("unreadable".into()))?;
    let mut seen = HashSet::new();
    let mut marks = Vec::new();
    for mut mark in annotations {
        // The reader's own carry its private entry; a reply belongs to the mark it answers; a hidden one is not shown.
        if mark.private.is_some() || mark.in_reply_to.is_some() || mark.hidden {
            continue;
        }
        let usable = match mark.subtype {
            Subtype::Highlight | Subtype::Underline => !mark.quads.is_empty(),
            Subtype::Ink => mark.ink.iter().any(|stroke| !stroke.is_empty()),
            Subtype::FreeText | Subtype::Text => mark.contents.as_deref().is_some_and(|words| !words.trim().is_empty()),
        };
        if !usable {
            other += 1;
            continue;
        }
        mark.name = stable_id(&mark);
        if seen.insert(mark.name.clone()) {
            marks.push(mark);
        }
    }
    Ok(Scan { marks, other })
}

/// What was brought in, and what could not be.
#[derive(Debug, Default)]
pub struct Brought {
    pub notes: Vec<Note>,
    /// Marks with nothing to hold them: a highlight with no text under it (a scan), or on a page the PDF lacks.
    pub left_out: usize,
}

/// The first and last glyph whose middle lies in one of `quads` (boxes `[left, top, right, bottom]` in the glyphs'
/// unit): the words a highlight covers. None when no glyph is under them.
pub fn glyphs_under(glyphs: &[PageGlyph], quads: &[[f32; 4]]) -> Option<(usize, usize)> {
    let mut found: Option<(usize, usize)> = None;
    for (n, glyph) in glyphs.iter().enumerate() {
        if glyph.text.trim().is_empty() {
            continue;
        }
        let x = (glyph.rect[0] + glyph.rect[2]) / 2.;
        let y = (glyph.rect[1] + glyph.rect[3]) / 2.;
        if quads.iter().any(|q| x >= q[0] && x <= q[2] && y >= q[1] && y <= q[3]) {
            found = Some(found.map_or((n, n), |(first, _)| (first, n)));
        }
    }
    found
}

/// The notes `marks` become, in order. The words under highlights are read with an engine of its own over `bytes`, so
/// it neither waits for the view's text nor disturbs it. Off the UI thread.
pub fn bring_in(bytes: &Arc<Vec<u8>>, marks: &[Annotation]) -> Result<Brought, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| bring_in_inner(bytes, marks)))
        .unwrap_or_else(|_| Err("unreadable".into()))
}

fn is_passage(mark: &Annotation) -> bool {
    matches!(mark.subtype, Subtype::Highlight | Subtype::Underline)
}

fn bring_in_inner(bytes: &Arc<Vec<u8>>, marks: &[Annotation]) -> Result<Brought, String> {
    let (mut engine, opened, mut answered) = Engine::open(bytes.clone())?;
    let sizes = opened.sizes.clone();
    // The pages whose words are needed: each highlight's, and the ones either side, which give a passage its context.
    let mut wanted = BTreeSet::new();
    for mark in marks.iter().filter(|mark| is_passage(mark)) {
        if mark.page >= 1 && mark.page <= sizes.len() {
            let page = mark.page - 1;
            wanted.extend(page.saturating_sub(1)..=(page + 1).min(sizes.len() - 1));
        }
    }
    for page in &wanted {
        engine.text(*page);
    }
    let mut texts: HashMap<usize, Arc<PageText>> = HashMap::new();
    while texts.len() < wanted.len() {
        match futures::executor::block_on(futures::StreamExt::next(&mut answered)) {
            Some(Done::Text(page, text)) => {
                texts.insert(page, text);
            }
            Some(_) => {}
            None => return Err("unreadable".into()),
        }
    }
    let indexes: HashMap<usize, PageIndex> = texts
        .iter()
        .map(|(page, text)| (*page, PageIndex::of(&text.glyphs)))
        .collect();

    let mut brought = Brought::default();
    let mut desk = 0;
    for mark in marks {
        if mark.page == 0 || mark.page > sizes.len() {
            brought.left_out += 1;
            continue;
        }
        let at = now();
        let hue = mark.colour.map(Hue::nearest).unwrap_or_default();
        let words = mark.contents.clone().unwrap_or_default().trim().to_owned();
        let [left, top, right, bottom] = mark.rect;
        let (kind, card) = match mark.subtype {
            Subtype::Highlight | Subtype::Underline => {
                let page = mark.page - 1;
                let passage = texts
                    .get(&page)
                    .and_then(|text| passage_of(mark, &text.glyphs, &indexes, page));
                let Some((passage, below)) = passage else {
                    brought.left_out += 1;
                    continue;
                };
                let card = (!words.is_empty()).then(|| Card {
                    text: words,
                    offset: [0., below + CARD_BELOW],
                    ..Card::default()
                });
                (Kind::Passage(passage), card)
            }
            Subtype::FreeText => {
                let size = [
                    (right - left).max(SMALLEST_CARD[0]),
                    (bottom - top).max(SMALLEST_CARD[1]),
                ];
                let card = Card {
                    text: words,
                    size,
                    ..Card::default()
                };
                (
                    Kind::Spot {
                        at: PagePoint::new(mark.page, left, top),
                    },
                    Some(card),
                )
            }
            Subtype::Text => {
                let (width, height) = sizes[mark.page - 1];
                let on_page = right > 0. && bottom > 0. && left < width && top < height;
                let card = Card {
                    text: words,
                    size: CARD_SIZE,
                    ..Card::default()
                };
                if on_page {
                    (
                        Kind::Spot {
                            at: PagePoint::new(mark.page, left, top),
                        },
                        Some(card),
                    )
                } else {
                    let step = (desk % DESK_STEPS) as f32 * DESK_STEP;
                    desk += 1;
                    (
                        Kind::Desk {
                            at: DeskSpot {
                                x: DESK_FIRST[0] + step,
                                y: DESK_FIRST[1] + step,
                            },
                        },
                        Some(card),
                    )
                }
            }
            Subtype::Ink => (
                Kind::Ink {
                    page: mark.page,
                    ink: Ink {
                        width: mark.width.filter(|width| *width > 0.).unwrap_or(PEN_WIDTH),
                        strokes: mark.ink.clone(),
                    },
                },
                None,
            ),
        };
        brought.notes.push(
            Note {
                id: NoteId(mark.name.clone()),
                hue,
                kind,
                card,
                created: if mark.created == 0 { at } else { mark.created },
                edited: if mark.modified == 0 { at } else { mark.modified },
                lifted: None,
            }
            .normal(),
        );
        if brought.notes.len() >= MOST_NOTES {
            break;
        }
    }
    Ok(brought)
}

/// The passage under a highlight's boxes on page `page` (from 0), and how far its last line's bottom lies below its first
/// line's top (for a card under it). None for no words under them, or none to anchor.
fn passage_of(
    mark: &Annotation,
    glyphs: &[PageGlyph],
    indexes: &HashMap<usize, PageIndex>,
    page: usize,
) -> Option<(Passage, f32)> {
    let (first, last) = glyphs_under(glyphs, &mark.quads)?;
    let anchor = anchor_of(&[Span { page, first, last }], indexes)?;
    let lines = reader::line_boxes(glyphs, first, last);
    let top = *lines.first()?;
    let below = lines.last().map_or(top[3], |line| line[3]) - top[1];
    let text = reader::text_between(glyphs, first, last);
    Some((
        Passage {
            anchor,
            at: PagePoint::new(page + 1, top[0], top[1]),
            text,
        },
        below,
    ))
}

/// What is remembered of one PDF's offer: the person said "Not now", and the marks already brought in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Memory {
    #[serde(default)]
    pub not_now: bool,
    #[serde(default)]
    pub imported: BTreeSet<String>,
}

/// The folder it is kept in: `pdf-imports`, beside `pdf-notes`.
fn folder() -> Option<PathBuf> {
    crate::pdf_notes::folder().map(|folder| folder.with_file_name("pdf-imports"))
}

fn memory_file(folder: &Path, key: &NotesKey) -> PathBuf {
    // The key is hex and a dash: safe as a file name.
    folder.join(format!("{}.json", key.0))
}

/// What is remembered for the PDF with `key`; nothing when nothing was, or the file cannot be read. Reads a file: off
/// the UI thread.
pub fn recall(key: &NotesKey) -> Memory {
    folder().map(|folder| recall_from(&folder, key)).unwrap_or_default()
}

pub fn recall_from(folder: &Path, key: &NotesKey) -> Memory {
    std::fs::read_to_string(memory_file(folder, key))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Keep `memory` for the PDF with `key`. Writes a file: off the UI thread.
pub fn remember(key: &NotesKey, memory: &Memory) {
    if let Some(folder) = folder()
        && let Err(error) = remember_to(&folder, key, memory)
    {
        log::warn!("what was brought in from other apps could not be kept: {error}");
    }
}

pub fn remember_to(folder: &Path, key: &NotesKey, memory: &Memory) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let mut staged = tempfile::NamedTempFile::new_in(folder)?;
    std::io::Write::write_all(&mut staged, serde_json::to_string(memory)?.as_bytes())?;
    staged.persist(memory_file(folder, key)).map_err(|error| error.error)?;
    Ok(())
}

/// The offer's words: how many marks there are, and the question.
pub fn offer_words(count: usize) -> String {
    if count == 1 {
        "This PDF has 1 highlight or note from another app. Bring it in?".into()
    } else {
        format!("This PDF has {count} highlights and notes from other apps. Bring them in?")
    }
}

#[cfg(test)]
#[path = "pdf_import_tests.rs"]
pub(crate) mod tests;
