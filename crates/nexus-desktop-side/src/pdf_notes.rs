//! Notes on a PDF, as the reader keeps them: cards stuck on a page, passages highlighted (a passage with words of its
//! own has a card too), ink drawn on the page, and loose notes on the desk beside it. Any card can be lifted off its
//! page onto the desk and put back exactly where it was.
//!
//! Places are on the file's pages (from 1), in points from a page's top left as drawn, as the reader lays pages out
//! (`pdf_layout.rs`): they hold at any zoom, layout and page theme. A passage holds its text anchor (`pdf_anchor.rs`),
//! which finds it again in the same file and in a slightly different copy. Every coordinate is kept to 1/64 of a point
//! (`snap`), so a card's ink moves between card and page space and back without losing a bit.
//!
//! The notes of a PDF are kept per file by the hash of its bytes (`key_of`), in a folder beside the app's settings, next
//! to `pdf-reading.json`: moving or renaming the file keeps them. A file whose bytes change (saved again, a new version)
//! carries the notes last kept for its path, for their passages to be found again, and failing that the notes last kept
//! for a file with the same identifier (`id_of`): a copy edited and moved. Loading and saving read and write files: call
//! them off the UI thread. Each PDF's notes are bounded (`MOST_NOTES`, `MOST_TEXT`, `MOST_POINTS`), so a damaged or huge
//! file never takes more than a few MB. A notes file that cannot be read whole is kept aside, never written over.
//!
//! Every note maps to the standard PDF annotation types (ISO 32000-2 §12.5), in a plain model of an annotation's
//! dictionary (`Annotation`): a card is a FreeText, a passage a Highlight (an Underline once it has a card), ink an Ink,
//! a desk note a Text; a card's ink and a passage's card are replies grouped with their note (`/IRT`, `/RT /Group`).
//! What no standard key holds (the text anchor, the desk, the lifted state) goes in one private entry, `/NexusNote`.
//! `to_annotations` and `from_annotations` round-trip without loss; nothing is written into a PDF yet.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::pdf_anchor::TextAnchor;
use crate::pdf_layout::Spot;

/// The most notes one PDF keeps.
pub const MOST_NOTES: usize = 5_000;
/// The most bytes of text one card keeps.
pub const MOST_TEXT: usize = 20_000;
/// The most ink points one PDF keeps, every note's together: about 1.6 MB.
pub const MOST_POINTS: usize = 200_000;
/// The paths remembered, to carry notes to a file whose bytes changed: the least recently opened past this are
/// forgotten.
const PATHS_KEPT: usize = 2_000;
/// The private entry of an annotation, for what no standard key holds.
pub const PRIVATE_KEY: &str = "NexusNote";
/// Where a desk note's icon sits on the first page, `[left, top, right, bottom]` in points.
pub const DESK_ICON: [f32; 4] = [8., 8., 32., 32.];
/// A card's size when it is first stuck on, in points: it scales with the zoom, as the page does. PROVISIONAL.
pub const CARD_SIZE: [f32; 2] = [150., 96.];
/// A pen stroke's width, in points.
pub const PEN_WIDTH: f32 = 1.5;
/// The colour of ink on a card: near black, as on paper.
pub const CARD_INK: u32 = 0x111113;

/// A note's colour: the five hues. The colour carries a meaning the person gives it (a category), never decoration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hue {
    /// PROVISIONAL: the colour a new note takes (`Hue::default()`).
    #[default]
    Apricot,
    Ice,
    Mint,
    Iris,
    Orchid,
}

impl Hue {
    pub const ALL: [Hue; 5] = [Hue::Apricot, Hue::Ice, Hue::Mint, Hue::Iris, Hue::Orchid];

    /// PROVISIONAL: the brand's five hues.
    pub fn rgb(self) -> u32 {
        match self {
            Hue::Apricot => 0xF1AD71,
            Hue::Ice => 0x68CCF5,
            Hue::Mint => 0x6FD5B0,
            Hue::Iris => 0xA9B8FF,
            Hue::Orchid => 0xDCA7EC,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Hue::Apricot => "Apricot",
            Hue::Ice => "Ice",
            Hue::Mint => "Mint",
            Hue::Iris => "Iris",
            Hue::Orchid => "Orchid",
        }
    }

    /// As a PDF colour (`/C`): red, green and blue from 0 to 1.
    pub fn pdf_colour(self) -> [f32; 3] {
        rgb_of(self.rgb())
    }

    /// The hue nearest a PDF colour: another app's highlight takes the closest of the five.
    pub fn nearest(colour: [f32; 3]) -> Hue {
        let distance = |hue: Hue| {
            let own = hue.pdf_colour();
            (0..3).map(|n| (own[n] - colour[n]).powi(2)).sum::<f32>()
        };
        Hue::ALL
            .into_iter()
            .min_by(|a, b| distance(*a).total_cmp(&distance(*b)))
            .unwrap_or_default()
    }
}

fn rgb_of(rgb: u32) -> [f32; 3] {
    [(rgb >> 16) & 0xFF, (rgb >> 8) & 0xFF, rgb & 0xFF].map(|channel| channel as f32 / 255.)
}

/// `value` to the nearest 1/64 of a point: sums and differences of such values stay exact in an `f32` across any page.
pub fn snap(value: f32) -> f32 {
    if value.is_finite() {
        (value * 64.).round() / 64.
    } else {
        0.
    }
}

/// A note's id: unique, kept for the note's life, and its annotation's name (`/NM`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NoteId(pub String);

impl NoteId {
    pub fn new() -> Self {
        Self(uuid::Uuid::new_v4().to_string())
    }
}

impl Default for NoteId {
    fn default() -> Self {
        Self::new()
    }
}

/// A place on a page: the file page (from 1), and points from its top left as drawn.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PagePoint {
    pub page: usize,
    pub x: f32,
    pub y: f32,
}

impl PagePoint {
    /// The point, snapped (`snap`).
    pub fn new(page: usize, x: f32, y: f32) -> Self {
        Self {
            page,
            x: snap(x),
            y: snap(y),
        }
    }

    /// The reading spot at this point's height on a page `height` points tall: where a jump to it lands, and the height
    /// of its flag.
    pub fn spot(self, height: f32) -> Spot {
        Spot {
            page: self.page,
            down: if height > 0. {
                (self.y / height).clamp(0., 1.)
            } else {
                0.
            },
        }
    }

    fn moved(self, by: [f32; 2]) -> Self {
        Self::new(self.page, self.x + by[0], self.y + by[1])
    }
}

/// A place on the desk beside the pages, in logical pixels from the view's top left. A note there is drawn within the
/// view whatever its size.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeskSpot {
    pub x: f32,
    pub y: f32,
}

/// Strokes of a pen, each a line through its points, all one width (points).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ink {
    pub width: f32,
    pub strokes: Vec<Vec<[f32; 2]>>,
}

impl Default for Ink {
    fn default() -> Self {
        Self {
            width: PEN_WIDTH,
            strokes: Vec::new(),
        }
    }
}

impl Ink {
    pub fn points(&self) -> usize {
        self.strokes.iter().map(Vec::len).sum()
    }

    fn snapped(mut self) -> Self {
        for point in self.strokes.iter_mut().flatten() {
            *point = point.map(snap);
        }
        self.strokes.retain(|stroke| !stroke.is_empty());
        if self.strokes.is_empty() || !(self.width > 0. && self.width.is_finite()) {
            self.width = PEN_WIDTH;
        }
        self.width = snap(self.width);
        self
    }

    fn moved(&self, by: [f32; 2]) -> Vec<Vec<[f32; 2]>> {
        self.strokes
            .iter()
            .map(|stroke| stroke.iter().map(|[x, y]| [snap(x + by[0]), snap(y + by[1])]).collect())
            .collect()
    }

    /// The box around the strokes, half a width out, `[left, top, right, bottom]`.
    fn bounds(strokes: &[Vec<[f32; 2]>], width: f32) -> [f32; 4] {
        let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for [x, y] in strokes.iter().flatten() {
            bounds = [
                bounds[0].min(*x),
                bounds[1].min(*y),
                bounds[2].max(*x),
                bounds[3].max(*y),
            ];
        }
        if bounds[0] > bounds[2] {
            return [0.; 4];
        }
        let half = width / 2.;
        [bounds[0] - half, bounds[1] - half, bounds[2] + half, bounds[3] + half]
    }
}

/// A card: a sticky note's words and ink. Its ink is in points from the card's top left. A passage's card sits at
/// `offset` from the passage's first line (its top left), so it follows the passage wherever it is found; a card stuck
/// on a page sits at its spot, its offset zero.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub text: String,
    pub offset: [f32; 2],
    pub size: [f32; 2],
    #[serde(default)]
    pub ink: Ink,
}

impl Default for Card {
    fn default() -> Self {
        Self {
            text: String::new(),
            offset: [0., 0.],
            size: CARD_SIZE,
            ink: Ink::default(),
        }
    }
}

/// A passage marked: its anchor, where its first line's top left was when it was marked (its place in page order
/// before it is found again), and its words as a copy reads them (for the Notes list and an export).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Passage {
    pub anchor: TextAnchor,
    pub at: PagePoint,
    pub text: String,
}

/// What a note is tied to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Kind {
    /// A card stuck on a page, its top left at `at`.
    Spot { at: PagePoint },
    /// A passage of text: highlighted, or with a card (words or ink of its own) underlined, with a line flag.
    Passage(Passage),
    /// Loose on the desk, tied to no page.
    Desk { at: DeskSpot },
    /// Drawn on the page itself with the pen: strokes in page points.
    Ink { page: usize, ink: Ink },
}

/// One note.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: NoteId,
    pub hue: Hue,
    pub kind: Kind,
    /// Its card. A spot or desk note always has one; a highlight has none until it gets words or ink; ink on the page
    /// never has one.
    pub card: Option<Card>,
    /// When it was made and last changed, in seconds since 1970.
    pub created: u64,
    pub edited: u64,
    /// While lifted off its page, its place on the desk; its home (`kind`) stays, outlined, to put it back exactly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifted: Option<DeskSpot>,
}

/// Seconds since 1970, now.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

impl Note {
    /// A new note of `kind` in `hue`, with `card`, made now.
    pub fn new(kind: Kind, hue: Hue, card: Option<Card>) -> Self {
        let at = now();
        Self {
            id: NoteId::new(),
            hue,
            kind,
            card,
            created: at,
            edited: at,
            lifted: None,
        }
        .normal()
    }

    /// The page it is on (from 1): none for a desk note. A lifted note keeps its home's.
    pub fn page(&self) -> Option<usize> {
        match &self.kind {
            Kind::Spot { at } => Some(at.page),
            Kind::Passage(passage) => Some(passage.at.page),
            Kind::Desk { .. } => None,
            Kind::Ink { page, .. } => Some(*page),
        }
    }

    /// Its place in page order: a card's top left, a passage's first line as marked, the top left of ink.
    pub fn point(&self) -> Option<PagePoint> {
        match &self.kind {
            Kind::Spot { at } => Some(*at),
            Kind::Passage(passage) => Some(passage.at),
            Kind::Desk { .. } => None,
            Kind::Ink { page, ink } => {
                let [left, top, ..] = Ink::bounds(&ink.strokes, ink.width);
                Some(PagePoint::new(*page, left, top))
            }
        }
    }

    /// A highlight: a passage without a card.
    pub fn is_highlight(&self) -> bool {
        matches!(self.kind, Kind::Passage(_)) && self.card.is_none()
    }

    /// The note as kept: every coordinate snapped, a spot or desk card at offset zero, text and ink within bounds.
    pub fn normal(mut self) -> Self {
        match &mut self.kind {
            Kind::Spot { at } => *at = PagePoint::new(at.page, at.x, at.y),
            Kind::Passage(passage) => passage.at = PagePoint::new(passage.at.page, passage.at.x, passage.at.y),
            Kind::Desk { at } => {
                *at = DeskSpot {
                    x: snap(at.x),
                    y: snap(at.y),
                }
            }
            Kind::Ink { ink, .. } => *ink = std::mem::take(ink).snapped(),
        }
        let keeps_offset = matches!(self.kind, Kind::Passage(_));
        if matches!(self.kind, Kind::Ink { .. }) {
            self.card = None;
        }
        if matches!(self.kind, Kind::Spot { .. } | Kind::Desk { .. }) && self.card.is_none() {
            self.card = Some(Card::default());
        }
        if let Some(card) = &mut self.card {
            card.offset = if keeps_offset { card.offset.map(snap) } else { [0., 0.] };
            card.size = card.size.map(|side| snap(side).max(1.));
            card.ink = std::mem::take(&mut card.ink).snapped();
            if card.text.len() > MOST_TEXT {
                let mut end = MOST_TEXT;
                while !card.text.is_char_boundary(end) {
                    end -= 1;
                }
                card.text.truncate(end);
            }
        }
        // Only a card on a page lifts off it.
        let liftable = matches!(self.kind, Kind::Spot { .. } | Kind::Passage(_)) && self.card.is_some();
        self.lifted = self.lifted.filter(|_| liftable).map(|at| DeskSpot {
            x: snap(at.x),
            y: snap(at.y),
        });
        self
    }

    /// Its ink points, on the page and on its card.
    pub fn points(&self) -> usize {
        let page = match &self.kind {
            Kind::Ink { ink, .. } => ink.points(),
            _ => 0,
        };
        page + self.card.as_ref().map_or(0, |card| card.ink.points())
    }
}

/// Adding or changing a note would pass a bound (`MOST_NOTES`, `MOST_POINTS`): nothing changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full;

/// The key a PDF's notes are kept by: the hash of its bytes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NotesKey(pub String);

/// The key of the PDF whose bytes are `bytes`: their length and two 64-bit XXH64 hashes. A full pass over the bytes
/// (a few ms for a large book): call it off the UI thread.
pub fn key_of(bytes: &[u8]) -> NotesKey {
    NotesKey(format!(
        "{:x}-{:016x}{:016x}",
        bytes.len(),
        xxh64(bytes, 0),
        xxh64(bytes, 0x9E37_79B9)
    ))
}

/// The first part of the PDF's file identifier (the `/ID` in its trailer, ISO 32000-2 §14.4), as hex: a writer keeps it
/// when it saves the document again, so it names a copy whose bytes changed and that moved. None without one written in
/// hex (as writers do), or with one too plain to tell documents apart (under 8 bytes, or one byte over and over). Reads
/// from the end, the last trailer first: at worst a pass over the bytes, so call it off the UI thread. PROVISIONAL: a
/// fallback after the bytes and the path (`load_from_id`), as two documents may share an identifier.
pub fn id_of(bytes: &[u8]) -> Option<String> {
    let mut end = bytes.len();
    while let Some(at) = bytes[..end].windows(3).rposition(|name| name == b"/ID") {
        end = at;
        // `/ID [<first> <second>]`, and not a longer name (`/IDTree`).
        let Some(first) = bytes[at + 3..]
            .trim_ascii_start()
            .strip_prefix(b"[")
            .and_then(|array| array.trim_ascii_start().strip_prefix(b"<"))
        else {
            continue;
        };
        let Some(close) = first.iter().take(1024).position(|byte| *byte == b'>') else {
            continue;
        };
        let hex: String = first[..close]
            .iter()
            .filter(|byte| !byte.is_ascii_whitespace())
            .map(|byte| char::from(byte.to_ascii_lowercase()))
            .collect();
        if !hex.bytes().all(|digit| digit.is_ascii_hexdigit()) {
            continue;
        }
        let plain = hex.len() < 16 || hex.as_bytes().chunks(2).all(|pair| pair == &hex.as_bytes()[..2]);
        return (!plain).then_some(hex);
    }
    None
}

/// One PDF's notes, as the view holds them while it is open.
#[derive(Clone, Debug, PartialEq)]
pub struct Notes {
    pub key: NotesKey,
    notes: Vec<Note>,
    /// Counts every change, so the view saves when it moves.
    revision: u64,
    /// Carried from the file's earlier bytes: the passages may have moved, and are found again before they show.
    pub carried: bool,
    /// The file's identifier (`id_of`), remembered with its path when the notes are saved.
    pub id: Option<String>,
}

impl Notes {
    pub fn new(key: NotesKey) -> Self {
        Self {
            key,
            notes: Vec::new(),
            revision: 0,
            carried: false,
            id: None,
        }
    }

    pub fn all(&self) -> &[Note] {
        &self.notes
    }

    pub fn is_empty(&self) -> bool {
        self.notes.is_empty()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn get(&self, id: &NoteId) -> Option<&Note> {
        self.notes.iter().find(|note| &note.id == id)
    }

    fn points(&self) -> usize {
        self.notes.iter().map(Note::points).sum()
    }

    /// Add `note` (kept `normal`). Past a bound, nothing is added.
    pub fn add(&mut self, note: Note) -> Result<(), Full> {
        let note = note.normal();
        if self.notes.len() >= MOST_NOTES || self.points() + note.points() > MOST_POINTS {
            return Err(Full);
        }
        self.notes.retain(|kept| kept.id != note.id);
        self.notes.push(note);
        self.revision += 1;
        Ok(())
    }

    /// Change the note `id` with `change`, marking it edited now. False when there is no such note; past a bound the
    /// note stays as it was.
    pub fn update(&mut self, id: &NoteId, change: impl FnOnce(&mut Note)) -> Result<bool, Full> {
        let points = self.points();
        let Some(note) = self.notes.iter_mut().find(|note| &note.id == id) else {
            return Ok(false);
        };
        let before = note.points();
        let mut changed = note.clone();
        change(&mut changed);
        changed.id = note.id.clone();
        changed.edited = now().max(note.edited);
        let changed = changed.normal();
        if points - before + changed.points() > MOST_POINTS {
            return Err(Full);
        }
        *note = changed;
        self.revision += 1;
        Ok(true)
    }

    /// Refresh a selector on the next write without changing the note's edit time.
    pub(crate) fn refresh_anchor(&mut self, id: &NoteId, old: &TextAnchor, new: TextAnchor) {
        if let Some(note) = self.notes.iter_mut().find(|note| &note.id == id)
            && let Kind::Passage(passage) = &mut note.kind
            && &passage.anchor == old
        {
            passage.anchor = new;
            self.revision += 1;
        }
    }

    /// Delete the note `id`, giving it back (to undo).
    pub fn delete(&mut self, id: &NoteId) -> Option<Note> {
        let at = self.notes.iter().position(|note| &note.id == id)?;
        self.revision += 1;
        Some(self.notes.remove(at))
    }

    /// Give the note `id` the colour `hue`. False when there is no such note.
    pub fn recolour(&mut self, id: &NoteId, hue: Hue) -> bool {
        self.update(id, |note| note.hue = hue).unwrap_or(false)
    }

    /// The notes on page `page` (from 1), lifted ones included (their outline stays on the page), in page order.
    pub fn on_page(&self, page: usize) -> Vec<&Note> {
        let mut on: Vec<&Note> = self.notes.iter().filter(|note| note.page() == Some(page)).collect();
        on.sort_by(|a, b| order(a, b));
        on
    }

    /// The notes lying on the desk: loose ones and lifted ones.
    pub fn on_desk(&self) -> Vec<&Note> {
        self.notes
            .iter()
            .filter(|note| matches!(note.kind, Kind::Desk { .. }) || note.lifted.is_some())
            .collect()
    }

    /// Every note in page order (by page, then down the page, then across), the desk's last, each group oldest first.
    pub fn in_page_order(&self) -> Vec<&Note> {
        let mut all: Vec<&Note> = self.notes.iter().collect();
        all.sort_by(|a, b| order(a, b));
        all
    }

    /// Notes read from a file, kept within the bounds: past them the last are left out.
    fn bounded(key: NotesKey, notes: Vec<Note>) -> Self {
        let mut kept = Self::new(key);
        for note in notes {
            if kept.add(note).is_err() {
                log::warn!("a PDF's notes passed their bounds; the rest were left out");
                break;
            }
        }
        kept.revision = 0;
        kept
    }
}

fn order(a: &Note, b: &Note) -> std::cmp::Ordering {
    let place = |note: &Note| {
        note.point()
            .map_or((usize::MAX, 0., 0.), |point| (point.page, point.y, point.x))
    };
    let (pa, pb) = (place(a), place(b));
    pa.0.cmp(&pb.0)
        .then(pa.1.total_cmp(&pb.1))
        .then(pa.2.total_cmp(&pb.2))
        .then(a.created.cmp(&b.created))
        .then(a.id.cmp(&b.id))
}

/// The folder the notes are kept in: `pdf-notes`, beside the app's settings and `pdf-reading.json`.
pub fn folder() -> Option<PathBuf> {
    crate::paths::app_settings_file().map(|file| file.with_file_name("pdf-notes"))
}

/// The notes kept for the PDF with key `key` at `path` (its full path, or another name the view knows it by). With
/// none kept for these bytes, the notes last kept for `path` (marked `carried`). Reads files: off the UI thread.
pub fn load(key: &NotesKey, path: &str) -> Notes {
    load_with_id(key, None, path)
}

/// As `load`, for a PDF whose identifier is `id` (`id_of`): with nothing kept for its bytes or its path, the notes last
/// kept for a file with the same identifier (a copy edited and moved), marked `carried`.
pub fn load_with_id(key: &NotesKey, id: Option<&str>, path: &str) -> Notes {
    match folder() {
        Some(folder) => load_from_id(&folder, key, id, path),
        None => Notes {
            id: id.map(str::to_owned),
            ..Notes::new(key.clone())
        },
    }
}

/// Keep `notes`, of the PDF at `path`. Writes files: off the UI thread.
pub fn save(notes: &Notes, path: &str) {
    if let Some(folder) = folder() {
        save_to(&folder, notes, path, now());
    }
}

fn notes_file(folder: &Path, key: &NotesKey) -> PathBuf {
    // The key is hex and a dash: safe as a file name.
    folder.join(format!("{}.json", key.0))
}

/// The version of the notes files this build writes and reads.
const VERSION: u64 = 1;

/// What a notes file holds.
enum Read {
    Missing,
    /// Its notes, and how many were damaged and left out.
    Notes(Vec<Note>, usize),
    /// Nothing this build can read: damaged, cut short, or written by another version.
    Unreadable,
}

fn read_notes(file: &Path) -> Read {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Read::Missing,
        Err(_) => return Read::Unreadable,
    };
    let Ok(mut all) = serde_json::from_str::<Value>(&text) else {
        return Read::Unreadable;
    };
    if all
        .get("version")
        .is_some_and(|version| version.as_u64() != Some(VERSION))
    {
        return Read::Unreadable;
    }
    let Some(notes) = all.get_mut("notes").and_then(Value::as_array_mut) else {
        return Read::Unreadable;
    };
    // Each note on its own: a damaged one is left out, never the rest.
    let count = notes.len();
    let read: Vec<Note> = notes
        .drain(..)
        .filter_map(|note| serde_json::from_value(note).ok())
        .collect();
    let damaged = count - read.len();
    Read::Notes(read, damaged)
}

fn read_paths(folder: &Path) -> Map<String, Value> {
    match std::fs::read_to_string(folder.join("paths.json")).map(|text| serde_json::from_str(&text)) {
        Ok(Ok(Value::Object(all))) => all,
        _ => Map::new(),
    }
}

/// One writer at a time: two views of one PDF saving at once would each write over the other's file.
fn writing() -> MutexGuard<'static, ()> {
    static WRITING: Mutex<()> = Mutex::new(());
    WRITING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Move `file`, which could not be read whole, aside as `<name>.aside-<seconds>.json` beside it: nothing is written over
/// what could not be read. Whether it moved. PROVISIONAL: kept for good, never cleaned up.
fn keep_aside(file: &Path) -> bool {
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    let at = now();
    let aside = (0..)
        .map(|n| match n {
            0 => file.with_file_name(format!("{name}.aside-{at}.json")),
            n => file.with_file_name(format!("{name}.aside-{at}-{n}.json")),
        })
        .find(|aside| !aside.exists())
        .unwrap_or_default();
    match std::fs::rename(file, &aside) {
        Ok(()) => {
            log::warn!(
                "a notes file could not be read whole; kept aside as {}",
                aside.display()
            );
            true
        }
        Err(error) => {
            log::warn!("a notes file could not be read whole, nor kept aside: {error}");
            false
        }
    }
}

#[cfg(test)]
fn load_from(folder: &Path, key: &NotesKey, path: &str) -> Notes {
    load_from_id(folder, key, None, path)
}

fn load_from_id(folder: &Path, key: &NotesKey, id: Option<&str>, path: &str) -> Notes {
    let identified = |notes: Notes| Notes {
        id: id.map(str::to_owned),
        ..notes
    };
    let file = notes_file(folder, key);
    match read_notes(&file) {
        Read::Notes(notes, 0) => return identified(Notes::bounded(key.clone(), notes)),
        Read::Notes(notes, _) => {
            // The damaged notes stay in the file kept aside; the rest are written back at once, so a later save never
            // drops the damaged ones unseen.
            let _writing = writing();
            if keep_aside(&file)
                && let Err(error) = write_whole(&file, &notes_text(key, &notes))
            {
                log::warn!("the PDF's notes could not be written back: {error}");
            }
            return identified(Notes::bounded(key.clone(), notes));
        }
        Read::Unreadable => {
            let _writing = writing();
            keep_aside(&file);
        }
        Read::Missing => {}
    }
    // None kept for these bytes: the notes last kept for this path, else for a file with the same identifier.
    let paths = read_paths(folder);
    let by_path = paths
        .get(path)
        .and_then(|entry| entry.get("key")?.as_str().map(|key| NotesKey(key.to_owned())))
        .filter(|earlier| earlier != key);
    let by_id = id.and_then(|id| key_by_id(&paths, id, key));
    for earlier in [by_path, by_id].into_iter().flatten() {
        if let Read::Notes(notes, _) = read_notes(&notes_file(folder, &earlier)) {
            return identified(Notes {
                carried: true,
                ..Notes::bounded(key.clone(), notes)
            });
        }
    }
    identified(Notes::new(key.clone()))
}

/// The key last kept for a file whose identifier is `id`, other than `key`.
fn key_by_id(paths: &Map<String, Value>, id: &str, key: &NotesKey) -> Option<NotesKey> {
    paths
        .values()
        .filter(|entry| entry.get("id").and_then(Value::as_str) == Some(id))
        .filter_map(|entry| Some((entry.get("at")?.as_u64()?, entry.get("key")?.as_str()?)))
        .filter(|(_, earlier)| *earlier != key.0)
        .max_by_key(|(at, _)| *at)
        .map(|(_, earlier)| NotesKey(earlier.to_owned()))
}

/// Write `text` to `file` whole: a crash mid-write leaves the old file.
fn write_whole(file: &Path, text: &str) -> std::io::Result<()> {
    let fresh = file.with_extension("json.new");
    std::fs::write(&fresh, text)?;
    std::fs::rename(&fresh, file)
}

fn notes_text(key: &NotesKey, notes: &[Note]) -> String {
    json!({ "version": VERSION, "key": key, "notes": notes }).to_string()
}

fn save_to(folder: &Path, notes: &Notes, path: &str, at: u64) {
    let _writing = writing();
    let written = std::fs::create_dir_all(folder).and_then(|()| {
        let file = notes_file(folder, &notes.key);
        if notes.is_empty() {
            // Nothing to keep: no file, but a file whose notes are all deleted must not come back.
            return match std::fs::remove_file(&file) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        }
        write_whole(&file, &notes_text(&notes.key, &notes.notes))?;
        let paths_file = folder.join("paths.json");
        let mut paths = read_paths(folder);
        if paths.is_empty() && paths_file.exists() {
            // Paths that could not be read are kept aside too, never written over.
            keep_aside(&paths_file);
        }
        remember(&mut paths, path, &notes.key, at, PATHS_KEPT);
        if let (Some(id), Some(Value::Object(entry))) = (&notes.id, paths.get_mut(path)) {
            entry.insert("id".into(), json!(id));
        }
        write_whole(&paths_file, &Value::Object(paths).to_string())
    });
    if let Err(error) = written {
        log::warn!("the PDF's notes could not be saved: {error}");
    }
}

/// Remember that the file at `path` had the key `key` at `at`, forgetting the least recently opened past `kept`.
fn remember(paths: &mut Map<String, Value>, path: &str, key: &NotesKey, at: u64, kept: usize) {
    paths.insert(path.to_owned(), json!({ "key": key, "at": at }));
    if paths.len() > kept {
        let mut opened: Vec<(String, u64)> = paths
            .iter()
            .map(|(path, entry)| (path.clone(), entry["at"].as_u64().unwrap_or(0)))
            .collect();
        opened.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
        for (path, _) in opened.split_off(kept) {
            paths.remove(&path);
        }
    }
}

// The PDF annotation model.

/// The annotation types notes map to (ISO 32000-2 §12.5.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subtype {
    /// A note's icon, its words in a pop-up: a desk note, which has no place on a page.
    Text,
    /// Words laid on the page in a box: a card.
    FreeText,
    /// Strokes: ink on a page or on a card.
    Ink,
    /// A passage without a card.
    Highlight,
    /// A passage with a card.
    Underline,
}

impl Subtype {
    pub fn name(self) -> &'static str {
        match self {
            Subtype::Text => "Text",
            Subtype::FreeText => "FreeText",
            Subtype::Ink => "Ink",
            Subtype::Highlight => "Highlight",
            Subtype::Underline => "Underline",
        }
    }
}

/// What no standard key holds, kept in the annotation's private entry (`PRIVATE_KEY`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Private {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passage: Option<Passage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desk: Option<DeskSpot>,
    /// A desk note's card size: its Text annotation's box is only its icon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifted: Option<DeskSpot>,
}

/// One annotation's dictionary, in the reader's terms: its page (from 1), and every box and point in points from the
/// page's top left as drawn. A writer turns them into the page's user space, `/IRT` names into references and times
/// into PDF dates.
#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    pub page: usize,
    pub subtype: Subtype,
    /// `/Rect`: `[left, top, right, bottom]`.
    pub rect: [f32; 4],
    /// `/NM`: the note's id; a reply's is the note's with `.card`, `.ink` or `.p<page>` after it.
    pub name: String,
    /// `/Contents`.
    pub contents: Option<String>,
    /// `/C`.
    pub colour: Option<[f32; 3]>,
    /// `/QuadPoints`, one box per line `[left, top, right, bottom]`.
    pub quads: Vec<[f32; 4]>,
    /// `/InkList`.
    pub ink: Vec<Vec<[f32; 2]>>,
    /// `/BS /W`.
    pub width: Option<f32>,
    /// `/IRT`, by the `/NM` of the annotation replied to, and `/RT /Group`: it moves and goes with that one.
    pub in_reply_to: Option<String>,
    /// `/CreationDate` and `/M`, in seconds since 1970.
    pub created: u64,
    pub modified: u64,
    /// `/F 2`: hidden (a desk note's ink, which has no place on a page).
    pub hidden: bool,
    pub private: Option<Private>,
}

impl Annotation {
    fn of(note: &Note, page: usize, subtype: Subtype, rect: [f32; 4], name: String) -> Self {
        Self {
            page,
            subtype,
            rect,
            name,
            contents: None,
            colour: Some(note.hue.pdf_colour()),
            quads: Vec::new(),
            ink: Vec::new(),
            width: None,
            in_reply_to: None,
            created: note.created,
            modified: note.edited,
            hidden: false,
            private: None,
        }
    }

    /// A card's ink, as an Ink annotation grouped with `parent`, the card's top left at `origin` on page `page`.
    fn card_ink(note: &Note, ink: &Ink, page: usize, origin: [f32; 2], parent: &str) -> Option<Self> {
        if ink.strokes.is_empty() {
            return None;
        }
        let strokes = ink.moved(origin);
        let mut annotation = Self::of(
            note,
            page,
            Subtype::Ink,
            Ink::bounds(&strokes, ink.width),
            format!("{}.ink", note.id.0),
        );
        annotation.colour = Some(rgb_of(CARD_INK));
        annotation.ink = strokes;
        annotation.width = Some(ink.width);
        annotation.in_reply_to = Some(parent.to_owned());
        Some(annotation)
    }
}

/// The annotations of `notes`. `lines` gives a passage's line boxes where it is found now, each with its page (from
/// 1), in reading order; None for an orphan, which keeps only its card, at its place when marked (a highlight without
/// a card is left out).
pub fn to_annotations(notes: &[Note], lines: impl Fn(&Note) -> Option<Vec<(usize, [f32; 4])>>) -> Vec<Annotation> {
    let mut out = Vec::new();
    for note in notes {
        let id = &note.id.0;
        let private = |passage: Option<&Passage>| Private {
            passage: passage.cloned(),
            lifted: note.lifted,
            ..Private::default()
        };
        match (&note.kind, &note.card) {
            (Kind::Spot { at }, Some(card)) => {
                let rect = [at.x, at.y, at.x + card.size[0], at.y + card.size[1]];
                let mut free = Annotation::of(note, at.page, Subtype::FreeText, rect, id.clone());
                free.contents = Some(card.text.clone());
                // Always present, if empty: it is what tells the reader's own marks from another app's (`pdf_import.rs`).
                free.private = Some(private(None));
                out.push(free);
                out.extend(Annotation::card_ink(note, &card.ink, at.page, [at.x, at.y], id));
            }
            (Kind::Passage(passage), card) => {
                let found = lines(note).unwrap_or_default();
                let first = found
                    .first()
                    .map_or(passage.at, |(page, line)| PagePoint::new(*page, line[0], line[1]));
                let subtype = if card.is_some() {
                    Subtype::Underline
                } else {
                    Subtype::Highlight
                };
                let mut pages: BTreeMap<usize, Vec<[f32; 4]>> = BTreeMap::new();
                for (page, line) in &found {
                    pages.entry(*page).or_default().push(line.map(snap));
                }
                let mut parent = None;
                for (page, quads) in pages {
                    let rect = quads.iter().fold(quads[0], |[l, t, r, b], q| {
                        [l.min(q[0]), t.min(q[1]), r.max(q[2]), b.max(q[3])]
                    });
                    let name = match &parent {
                        None => id.clone(),
                        Some(_) => format!("{id}.p{page}"),
                    };
                    let mut mark = Annotation::of(note, page, subtype, rect, name);
                    mark.quads = quads;
                    match &parent {
                        None => mark.private = Some(private(Some(passage))),
                        Some(first) => mark.in_reply_to = Some(String::clone(first)),
                    }
                    parent.get_or_insert_with(|| id.clone());
                    out.push(mark);
                }
                let Some(card) = card else {
                    continue;
                };
                let at = first.moved(card.offset);
                let rect = [at.x, at.y, at.x + card.size[0], at.y + card.size[1]];
                let card_name = match parent {
                    Some(_) => format!("{id}.card"),
                    None => id.clone(),
                };
                let mut free = Annotation::of(note, at.page, Subtype::FreeText, rect, card_name.clone());
                free.contents = Some(card.text.clone());
                match parent {
                    Some(parent) => free.in_reply_to = Some(parent),
                    // An orphan: its card carries the passage.
                    None => free.private = Some(private(Some(passage))),
                }
                out.push(free);
                out.extend(Annotation::card_ink(note, &card.ink, at.page, [at.x, at.y], &card_name));
            }
            (Kind::Desk { at }, Some(card)) => {
                let mut text = Annotation::of(note, 1, Subtype::Text, DESK_ICON, id.clone());
                text.contents = Some(card.text.clone());
                text.private = Some(Private {
                    desk: Some(*at),
                    size: Some(card.size),
                    ..Private::default()
                });
                out.push(text);
                if let Some(mut ink) = Annotation::card_ink(note, &card.ink, 1, [0., 0.], id) {
                    ink.hidden = true;
                    out.push(ink);
                }
            }
            (Kind::Ink { page, ink }, _) => {
                let mut drawn = Annotation::of(
                    note,
                    *page,
                    Subtype::Ink,
                    Ink::bounds(&ink.strokes, ink.width),
                    id.clone(),
                );
                drawn.ink = ink.strokes.clone();
                drawn.width = Some(ink.width);
                drawn.private = Some(Private::default());
                out.push(drawn);
            }
            // A spot or desk note without its card is never kept (`Note::normal`).
            (Kind::Spot { .. } | Kind::Desk { .. }, None) => {}
        }
    }
    out
}

/// The notes in `annotations`, as `to_annotations` writes them. Another app's annotations (no private entry where one
/// is needed, or a type notes never use) are left out, and counted.
pub fn from_annotations(annotations: &[Annotation]) -> (Vec<Note>, usize) {
    let by_name: HashMap<&str, &Annotation> = annotations.iter().map(|a| (a.name.as_str(), a)).collect();
    let replies = |parent: &str, subtype: Subtype| {
        annotations
            .iter()
            .find(move |a| a.in_reply_to.as_deref() == Some(parent) && a.subtype == subtype)
    };
    let card_ink = |parent: &str, origin: [f32; 2]| {
        replies(parent, Subtype::Ink).map_or_else(Ink::default, |ink| Ink {
            width: ink.width.unwrap_or(PEN_WIDTH),
            strokes: ink
                .ink
                .iter()
                .map(|stroke| {
                    stroke
                        .iter()
                        .map(|[x, y]| [snap(x - origin[0]), snap(y - origin[1])])
                        .collect()
                })
                .collect(),
        })
    };
    let mut notes = Vec::new();
    let mut skipped = 0;
    for annotation in annotations.iter().filter(|a| a.in_reply_to.is_none()) {
        let private = annotation.private.clone().unwrap_or_default();
        let hue = annotation.colour.map(Hue::nearest).unwrap_or_default();
        let [left, top, right, bottom] = annotation.rect;
        let card = |text: &Option<String>, parent: &str, origin: [f32; 2], offset: [f32; 2], size: [f32; 2]| Card {
            text: text.clone().unwrap_or_default(),
            offset,
            size,
            ink: card_ink(parent, origin),
        };
        let (kind, card) = match (annotation.subtype, private.passage.clone(), private.desk) {
            (Subtype::FreeText, None, None) => (
                Kind::Spot {
                    at: PagePoint::new(annotation.page, left, top),
                },
                Some(card(
                    &annotation.contents,
                    &annotation.name,
                    [left, top],
                    [0., 0.],
                    [right - left, bottom - top],
                )),
            ),
            // An orphan passage's card.
            (Subtype::FreeText, Some(passage), None) => {
                let offset = [snap(left - passage.at.x), snap(top - passage.at.y)];
                let size = [right - left, bottom - top];
                let card = card(&annotation.contents, &annotation.name, [left, top], offset, size);
                (Kind::Passage(passage), Some(card))
            }
            (Subtype::Highlight | Subtype::Underline, Some(passage), None) => {
                let first = annotation
                    .quads
                    .first()
                    .map_or(passage.at, |quad| PagePoint::new(annotation.page, quad[0], quad[1]));
                let name = format!("{}.card", annotation.name);
                let card = by_name
                    .get(name.as_str())
                    .filter(|_| annotation.subtype == Subtype::Underline)
                    .map(|free| {
                        let [l, t, r, b] = free.rect;
                        card(
                            &free.contents,
                            &free.name,
                            [l, t],
                            [snap(l - first.x), snap(t - first.y)],
                            [r - l, b - t],
                        )
                    });
                (Kind::Passage(passage), card)
            }
            (Subtype::Text, None, Some(desk)) => (
                Kind::Desk { at: desk },
                Some(card(
                    &annotation.contents,
                    &annotation.name,
                    [0., 0.],
                    [0., 0.],
                    private.size.unwrap_or(CARD_SIZE),
                )),
            ),
            (Subtype::Ink, None, None) => (
                Kind::Ink {
                    page: annotation.page,
                    ink: Ink {
                        width: annotation.width.unwrap_or(PEN_WIDTH),
                        strokes: annotation.ink.clone(),
                    },
                },
                None,
            ),
            _ => {
                skipped += 1;
                continue;
            }
        };
        notes.push(
            Note {
                id: NoteId(annotation.name.clone()),
                hue,
                kind,
                card,
                created: annotation.created,
                edited: annotation.modified,
                lifted: private.lifted,
            }
            .normal(),
        );
    }
    (notes, skipped)
}

// XXH64 (Yann Collet's xxHash, 64-bit), for `key_of`: fast over a whole PDF, and the same on every machine and build.

const P1: u64 = 0x9E37_79B1_85EB_CA87;
const P2: u64 = 0xC2B2_AE3D_27D4_EB4F;
const P3: u64 = 0x1656_67B1_9E37_79F9;
const P4: u64 = 0x85EB_CA77_C2B2_AE63;
const P5: u64 = 0x27D4_EB2F_1656_67C5;

fn xxh_round(acc: u64, input: u64) -> u64 {
    acc.wrapping_add(input.wrapping_mul(P2))
        .rotate_left(31)
        .wrapping_mul(P1)
}

fn xxh_merge(acc: u64, lane: u64) -> u64 {
    (acc ^ xxh_round(0, lane)).wrapping_mul(P1).wrapping_add(P4)
}

fn read_u64(bytes: &[u8]) -> u64 {
    u64::from_le_bytes(bytes[..8].try_into().unwrap_or_default())
}

fn read_u32(bytes: &[u8]) -> u64 {
    u64::from(u32::from_le_bytes(bytes[..4].try_into().unwrap_or_default()))
}

pub(crate) fn xxh64(data: &[u8], seed: u64) -> u64 {
    let mut rest = data;
    let mut hash = if data.len() >= 32 {
        let mut lanes = [
            seed.wrapping_add(P1).wrapping_add(P2),
            seed.wrapping_add(P2),
            seed,
            seed.wrapping_sub(P1),
        ];
        while rest.len() >= 32 {
            for (n, lane) in lanes.iter_mut().enumerate() {
                *lane = xxh_round(*lane, read_u64(&rest[n * 8..]));
            }
            rest = &rest[32..];
        }
        let mut hash = lanes[0]
            .rotate_left(1)
            .wrapping_add(lanes[1].rotate_left(7))
            .wrapping_add(lanes[2].rotate_left(12))
            .wrapping_add(lanes[3].rotate_left(18));
        for lane in lanes {
            hash = xxh_merge(hash, lane);
        }
        hash
    } else {
        seed.wrapping_add(P5)
    };
    hash = hash.wrapping_add(data.len() as u64);
    while rest.len() >= 8 {
        hash ^= xxh_round(0, read_u64(rest));
        hash = hash.rotate_left(27).wrapping_mul(P1).wrapping_add(P4);
        rest = &rest[8..];
    }
    if rest.len() >= 4 {
        hash ^= read_u32(rest).wrapping_mul(P1);
        hash = hash.rotate_left(23).wrapping_mul(P2).wrapping_add(P3);
        rest = &rest[4..];
    }
    for &byte in rest {
        hash ^= u64::from(byte).wrapping_mul(P5);
        hash = hash.rotate_left(11).wrapping_mul(P1);
    }
    hash ^= hash >> 33;
    hash = hash.wrapping_mul(P2);
    hash ^= hash >> 29;
    hash = hash.wrapping_mul(P3);
    hash ^ (hash >> 32)
}

#[cfg(test)]
#[path = "pdf_notes_tests.rs"]
mod tests;
