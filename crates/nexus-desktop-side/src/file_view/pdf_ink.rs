//! Ink in the PDF reader: the Pen (P) draws on a page, or on a note's card, and the Eraser (E) rubs out whole strokes.
//! Each pointer event is smoothed by a one-euro filter (`OneEuro`), in the target's own points, and a stroke
//! is drawn as uniform Catmull-Rom curves, each span one cubic (`curve`). A stroke goes on a target (a page, or a card)
//! through a transform from the view to its points (`Target`, `target_point`), so it stays put through zoom, layout and
//! page theme: notes keep points, never pixels.
//!
//! Only the stroke being drawn is a path each frame. Ink finished on a page is drawn once into transparent bitmaps,
//! off the UI thread, and the page paints those images whatever its strokes: a thousand strokes as paths cost half a
//! second a frame, as bitmaps the same as none. A page's strokes are split into chunks, the tiles of `TILE` points a
//! stroke's centre falls in, with one bitmap per chunk, zoom bucket and theme, so a stroke added or rubbed out redraws
//! only its own chunk, and the rest keep their bitmaps. While a chunk's bitmap is drawn again, a stroke added shows the
//! bitmap it has with the new one as a path over it; any other change (a stroke rubbed out) hides the old bitmap at
//! once, the chunk's strokes as they are now drawn as paths (a chunk is small), so a rubbed out stroke is gone the next
//! frame whatever the page holds. A zoom or theme change keeps the bitmap it has meanwhile. Each bitmap is counted by
//! the reader's memory cap (`Holder::NoteInk`) and freed with `free_image` once its page is no longer shown, or once
//! a fresher one shows. A card's ink is a few strokes: always paths.
//!
//! ⌘Z takes back the last stroke drawn or the strokes last rubbed out; Escape first cancels a stroke being drawn (or
//! puts back what a drag of the eraser rubbed out), then puts the tool down.

use std::collections::HashMap;
use std::time::Instant;

use super::super::pdf_engine::{Key, bucket_scale, capped_bucket};
use super::super::pdf_layout::Zoom;
use super::super::pdf_notes::{CARD_INK, Full, Hue, Ink, Kind, Note, NoteId, Notes, PEN_WIDTH, snap};
use super::pdf_canvas::free_image;
use super::pdf_marks::{MarkupTool, PagePlace};
use super::pdf_memory::{self, Held, Holder, Rank, Slot};
use super::*;

// The Pen and the Eraser (P and E, toggles), and taking back the last stroke (⌘Z), from the page.
actions!(file_view, [PdfPenTool, PdfEraserTool, UndoPdfInk]);

/// The keys of the Pen and the Eraser, and of taking ink back (`main.rs`).
pub const PEN_KEYS: &str = "p";
pub const ERASER_KEYS: &str = "e";
pub const UNDO_INK_KEYS: &str = if cfg!(target_os = "macos") { "cmd-z" } else { "ctrl-z" };
/// PROVISIONAL: ink on a page, as 0xRRGGBB: a near black, as a pen on paper, the same as a card's. On Sepia and Dark
/// pages it takes the theme's ink as the page's own text does (`Theme::recolour`): a dark brown on Sepia, a light grey
/// on Dark, so it stays legible on every page.
pub(super) const PAGE_INK: u32 = 0x111113;

/// The one-euro filter's settings: the cutoff at rest (Hz), how fast it opens with speed, and the speed's own cutoff.
/// Measured on strokes at 120 Hz with jitter: 92% of the path kept, a lag of 2.6 px.
const MIN_CUTOFF: f64 = 1.0;
const BETA: f64 = 0.02;
const D_CUTOFF: f64 = 1.0;

/// How near the pointer, in logical pixels, the eraser takes a stroke.
const ERASER_REACH: f32 = 6.;

/// A point closer to the last than this, in logical pixels, adds nothing to a stroke.
const MIN_STEP: f32 = 0.5;

/// PROVISIONAL: the side, in page points, of the tiles a page's strokes are split into, one bitmap each. Smaller tiles
/// redraw less for a change and draw fewer paths meanwhile, and take more bitmaps; a Letter page has about 35 of 128.
const TILE: f32 = 128.;

/// A tile of a page, by its column and row.
type Tile = (i32, i32);

/// How many changes ⌘Z can take back.
const MOST_UNDO: usize = 200;

/// Strokes, each a line through its points.
pub(super) type Strokes = Vec<Vec<[f32; 2]>>;

/// What a stroke is drawn on: a page (the file page, from 1), or a note's card.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Target {
    Page(usize),
    Card(NoteId),
}

/// The one-euro filter (Casiez, Roussel and Vogel, 2012) on a point: a low-pass on each axis whose cutoff rises with
/// speed, so a slow hand loses its jitter and a fast one keeps up. Both axes take one cutoff, from the speed along the
/// path, so a straight hand draws a straight line (a cutoff per axis would lag one axis more than the other).
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct OneEuro {
    /// The last time (seconds), point and velocity.
    last: Option<(f64, [f64; 2], [f64; 2])>,
}

impl OneEuro {
    /// The point `at` at `t` seconds, smoothed.
    pub(super) fn filter(&mut self, at: [f64; 2], t: f64) -> [f64; 2] {
        let alpha = |cutoff: f64, dt: f64| {
            let tau = 1. / (2. * std::f64::consts::PI * cutoff);
            1. / (1. + tau / dt)
        };
        let Some((last_t, last, last_velocity)) = self.last else {
            self.last = Some((t, at, [0., 0.]));
            return at;
        };
        let dt = (t - last_t).max(1e-4);
        let a = alpha(D_CUTOFF, dt);
        let velocity = [0, 1].map(|n| last_velocity[n] + a * ((at[n] - last[n]) / dt - last_velocity[n]));
        let a = alpha(MIN_CUTOFF + BETA * velocity[0].hypot(velocity[1]), dt);
        let smoothed = [0, 1].map(|n| last[n] + a * (at[n] - last[n]));
        self.last = Some((t, smoothed, velocity));
        smoothed
    }
}

/// A stroke being drawn: on what, its points so far (smoothed, in the target's points), and the filters.
pub(super) struct Live {
    pub(super) target: Target,
    pub(super) points: Vec<[f32; 2]>,
    filter: OneEuro,
    started: Instant,
}

impl Live {
    /// A stroke pressed at `at`, at `now`.
    pub(super) fn new(target: Target, at: [f32; 2], now: Instant) -> Self {
        let mut live = Self {
            target,
            points: Vec::new(),
            filter: OneEuro::default(),
            started: now,
        };
        live.add_at(at, 0., 0.);
        live
    }

    /// The pointer at `at` at `now`; `step` is the least move that counts, in points.
    fn add(&mut self, at: [f32; 2], now: Instant, step: f32) {
        let t = now.saturating_duration_since(self.started).as_secs_f64();
        self.add_at(at, t, step);
    }

    /// Let go at `at`: the filter lags a moving hand, so the stroke ends where the pen lifted, not short of it.
    fn release(&mut self, at: [f32; 2], step: f32) {
        let far = self
            .points
            .last()
            .is_none_or(|last| (at[0] - last[0]).hypot(at[1] - last[1]) >= step);
        if far {
            self.points.push(at);
        }
    }

    /// The pointer at `at`, `t` seconds into the stroke: smoothed, and kept unless it barely moved.
    pub(super) fn add_at(&mut self, at: [f32; 2], t: f64, step: f32) {
        let smoothed = self.filter.filter(at.map(f64::from), t).map(|value| value as f32);
        let moved = self
            .points
            .last()
            .is_none_or(|last| (smoothed[0] - last[0]).hypot(smoothed[1] - last[1]) >= step);
        if moved {
            self.points.push(smoothed);
        }
    }

    /// The stroke as kept: snapped; a press without a move a dot, a point and one a hair beside it.
    fn finished(self) -> (Target, Vec<[f32; 2]>) {
        let mut points: Vec<[f32; 2]> = self.points.iter().map(|point| point.map(snap)).collect();
        points.dedup();
        if let [only] = points[..] {
            points.push([only[0] + 1. / 64., only[1]]);
        }
        (self.target, points)
    }
}

/// The eraser being dragged: on what, where it was last, and the strokes it has rubbed out so far, with their notes.
struct Erasing {
    target: Target,
    last: [f32; 2],
    removed: Vec<(NoteId, Vec<[f32; 2]>)>,
}

/// A change ⌘Z takes back.
enum Undo {
    Drew(Target, Vec<[f32; 2]>),
    Erased(Target, Vec<(NoteId, Vec<[f32; 2]>)>),
}

/// One chunk of a page's ink at a zoom bucket and theme: what the memory cap lets go by.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(super) struct InkKey {
    key: Key,
    tile: Tile,
}

/// A chunk of a page's finished ink: the tile its strokes' centres are in, the strokes (the same `Arc` while they are
/// the same, so a bitmap knows it is fresh by pointer) and the box of the page they cover (points).
#[derive(Clone)]
struct Chunk {
    tile: Tile,
    strokes: Arc<Strokes>,
    rect: [f32; 4],
}

/// A page's chunks as of a notes revision, and the strokes' width.
struct PageChunks {
    revision: u64,
    chunks: Arc<Vec<Chunk>>,
    width: f32,
}

/// A chunk's finished ink drawn once: the chunk, bucket and theme it is for, the box of the page it covers (points),
/// the strokes it was drawn from, and the frame that last showed it.
struct Bitmap {
    key: InkKey,
    rect: [f32; 4],
    image: Arc<RenderImage>,
    strokes: Arc<Strokes>,
    used: u64,
}

/// One open PDF's ink: the stroke being drawn or the eraser being dragged, what ⌘Z takes back, and each page's ink as
/// bitmaps.
#[derive(Default)]
pub(super) struct PdfInk {
    pub(super) live: Option<Live>,
    erasing: Option<Erasing>,
    undo: Vec<Undo>,
    /// The chunks of each page (from 1) as of a notes revision, and the strokes' width.
    strokes: HashMap<usize, PageChunks>,
    bitmaps: Vec<Bitmap>,
    /// The bitmaps being drawn, by page (from 0) and tile, each by its turn.
    building: HashMap<(usize, Tile), u64>,
    turn: u64,
    /// Let go outside a frame: freed with the window at the next.
    retired: Vec<Arc<RenderImage>>,
    /// The bitmap each chunk of a page shown (from 0) shows this frame.
    chosen: HashMap<(usize, Tile), InkKey>,
    frame: u64,
}

impl PdfInk {
    /// Whether Escape is the ink's: a stroke being drawn or an eraser being dragged, to cancel. (The tool in hand is
    /// put down as any markup tool is, `FileView::escape_note_tools`.)
    pub(super) fn takes_escape(&self) -> bool {
        self.live.is_some() || self.erasing.is_some()
    }

    fn dragging(&self) -> Option<&Target> {
        self.live
            .as_ref()
            .map(|live| &live.target)
            .or(self.erasing.as_ref().map(|erasing| &erasing.target))
    }

    /// The chunks of the strokes on page `page` (from 1) and their width; a chunk keeps its `Arc` while its strokes
    /// have not changed.
    fn chunks_of(&mut self, notes: &Notes, page: usize) -> (Arc<Vec<Chunk>>, f32) {
        let revision = notes.revision();
        if let Some(seen) = self.strokes.get(&page)
            && seen.revision == revision
        {
            return (seen.chunks.clone(), seen.width);
        }
        let (strokes, width) = page_strokes(notes, page);
        let old = self.strokes.get(&page).map(|seen| seen.chunks.clone());
        let chunks = split(strokes, width, old.as_deref().map_or(&[], Vec::as_slice));
        let chunks = Arc::new(chunks);
        self.strokes.insert(
            page,
            PageChunks {
                revision,
                chunks: chunks.clone(),
                width,
            },
        );
        (chunks, width)
    }

    /// The bitmaps held, for the cap: those shown this frame are visible, those let go wait for the next.
    pub(super) fn held(&self) -> Vec<Held> {
        let bitmaps = self.bitmaps.iter().map(|bitmap| Held {
            slot: Slot::NoteInk(bitmap.key),
            holder: Holder::NoteInk,
            bytes: pdf_memory::bytes(&bitmap.image),
            rank: if bitmap.used == self.frame {
                Rank::Visible
            } else {
                Rank::Off
            },
            order: bitmap.used,
        });
        let retired = self.retired.iter().map(|image| Held {
            slot: Slot::Fixed,
            holder: Holder::LetGo,
            bytes: pdf_memory::bytes(image),
            rank: Rank::Off,
            order: 0,
        });
        bitmaps.chain(retired).collect()
    }

    /// Let go of the bitmap at `key`, to be freed.
    pub(super) fn let_go(&mut self, key: InkKey) -> Option<Arc<RenderImage>> {
        let at = self.bitmaps.iter().position(|bitmap| bitmap.key == key)?;
        self.chosen.retain(|_, chosen| *chosen != key);
        Some(self.bitmaps.remove(at).image)
    }

    /// Every bitmap held, to be freed: the document goes.
    pub(super) fn take_images(&mut self) -> Vec<Arc<RenderImage>> {
        self.chosen.clear();
        self.building.clear();
        let mut gone: Vec<Arc<RenderImage>> = self.bitmaps.drain(..).map(|bitmap| bitmap.image).collect();
        gone.append(&mut self.retired);
        gone
    }

    #[cfg(test)]
    pub(super) fn bitmap_keys(&self) -> Vec<Key> {
        self.bitmaps.iter().map(|bitmap| bitmap.key.key).collect()
    }

    /// The bitmap images held, by chunk.
    #[cfg(test)]
    pub(super) fn chunk_images(&self) -> HashMap<InkKey, Arc<RenderImage>> {
        self.bitmaps
            .iter()
            .map(|bitmap| (bitmap.key, bitmap.image.clone()))
            .collect()
    }

    /// Whether any bitmap is being drawn.
    #[cfg(test)]
    pub(super) fn is_building(&self) -> bool {
        !self.building.is_empty()
    }

    #[cfg(test)]
    pub(super) fn bitmap_images(&self) -> Vec<Arc<RenderImage>> {
        self.bitmaps.iter().map(|bitmap| bitmap.image.clone()).collect()
    }
}

/// The strokes on page `page` (from 1), every page ink note's on it, and their width.
pub(super) fn page_strokes(notes: &Notes, page: usize) -> (Strokes, f32) {
    let mut strokes = Vec::new();
    let mut width = None;
    for note in notes.on_page(page) {
        if let Kind::Ink { ink, .. } = &note.kind {
            strokes.extend(ink.strokes.iter().cloned());
            width.get_or_insert(ink.width);
        }
    }
    (strokes, width.unwrap_or(PEN_WIDTH))
}

/// The ids of the page ink notes on page `page` (from 1).
fn ink_notes(notes: &Notes, page: usize) -> Vec<NoteId> {
    notes
        .on_page(page)
        .into_iter()
        .filter(|note| matches!(note.kind, Kind::Ink { .. }))
        .map(|note| note.id.clone())
        .collect()
}

/// The strokes of the note `id`, on its page or on its card.
fn strokes_mut(note: &mut Note) -> Option<&mut Strokes> {
    match &mut note.kind {
        Kind::Ink { ink, .. } => Some(&mut ink.strokes),
        _ => note.card.as_mut().map(|card| &mut card.ink.strokes),
    }
}

/// Add `stroke` (target points, snapped) to `target`: a page's ink, made with the first stroke on it, or a card's.
pub(super) fn add_stroke(notes: &mut Notes, target: &Target, stroke: Vec<[f32; 2]>) -> Result<(), Full> {
    match target {
        Target::Page(page) => match ink_notes(notes, *page).first() {
            Some(id) => notes
                .update(id, |note| {
                    if let Some(strokes) = strokes_mut(note) {
                        strokes.push(stroke);
                    }
                })
                .map(drop),
            None => notes.add(Note::new(
                Kind::Ink {
                    page: *page,
                    ink: Ink {
                        width: PEN_WIDTH,
                        strokes: vec![stroke],
                    },
                },
                Hue::default(),
                None,
            )),
        },
        Target::Card(id) => notes
            .update(id, |note| {
                if let Some(card) = &mut note.card {
                    card.ink.strokes.push(stroke);
                }
            })
            .map(drop),
    }
}

/// The notes `target`'s strokes are kept in.
fn target_notes(notes: &Notes, target: &Target) -> Vec<NoteId> {
    match target {
        Target::Page(page) => ink_notes(notes, *page),
        Target::Card(id) => notes.get(id).map(|note| note.id.clone()).into_iter().collect(),
    }
}

/// Rub out every stroke of `target` that passes within `reach` points of the segment from `from` to `to` (half its
/// width counted): whole strokes. A page's ink note left with none goes. The strokes rubbed out, with their notes.
pub(super) fn erase(
    notes: &mut Notes,
    target: &Target,
    from: [f32; 2],
    to: [f32; 2],
    reach: f32,
) -> Vec<(NoteId, Vec<[f32; 2]>)> {
    let mut removed = Vec::new();
    for id in target_notes(notes, target) {
        let Some(note) = notes.get(&id) else {
            continue;
        };
        let (strokes, width) = match &note.kind {
            Kind::Ink { ink, .. } => (&ink.strokes, ink.width),
            _ => match &note.card {
                Some(card) => (&card.ink.strokes, card.ink.width),
                None => continue,
            },
        };
        let near = reach + width / 2.;
        let touched: Vec<usize> = strokes
            .iter()
            .enumerate()
            .filter(|(_, stroke)| touches(stroke, from, to, near))
            .map(|(n, _)| n)
            .collect();
        if touched.is_empty() {
            continue;
        }
        let page_ink = matches!(note.kind, Kind::Ink { .. });
        let mut left = 0;
        let _ = notes.update(&id, |note| {
            if let Some(strokes) = strokes_mut(note) {
                let mut n = 0;
                strokes.retain(|stroke| {
                    let keep = !touched.contains(&n);
                    if !keep {
                        removed.push((id.clone(), stroke.clone()));
                    }
                    n += 1;
                    keep
                });
                left = strokes.len();
            }
        });
        if page_ink && left == 0 {
            notes.delete(&id);
        }
    }
    removed
}

/// Put strokes rubbed out back on their notes; a page ink note gone comes back with its id.
fn put_back(notes: &mut Notes, target: &Target, removed: Vec<(NoteId, Vec<[f32; 2]>)>) {
    for (id, stroke) in removed {
        if notes.get(&id).is_some() {
            let _ = notes.update(&id, |note| {
                if let Some(strokes) = strokes_mut(note) {
                    strokes.push(stroke);
                }
            });
        } else if let Target::Page(page) = target {
            let mut note = Note::new(
                Kind::Ink {
                    page: *page,
                    ink: Ink {
                        width: PEN_WIDTH,
                        strokes: vec![stroke],
                    },
                },
                Hue::default(),
                None,
            );
            note.id = id;
            let _ = notes.add(note);
        }
    }
}

/// Take the last stroke equal to `stroke` off `target`; a page ink note left with none goes.
fn take_off(notes: &mut Notes, target: &Target, stroke: &[[f32; 2]]) {
    for id in target_notes(notes, target).into_iter().rev() {
        let mut found = false;
        let mut left = 0;
        let _ = notes.update(&id, |note| {
            if let Some(strokes) = strokes_mut(note)
                && let Some(at) = strokes.iter().rposition(|kept| kept == stroke)
            {
                strokes.remove(at);
                found = true;
                left = strokes.len();
            }
        });
        if found {
            if left == 0 && matches!(target, Target::Page(_)) {
                notes.delete(&id);
            }
            return;
        }
    }
}

/// Whether `stroke` passes within `near` of the segment from `a` to `b`.
fn touches(stroke: &[[f32; 2]], a: [f32; 2], b: [f32; 2], near: f32) -> bool {
    let Some(first) = stroke.first() else {
        return false;
    };
    // Its box first: most strokes are nowhere near.
    let mut bounds = [first[0], first[1], first[0], first[1]];
    for [x, y] in stroke {
        bounds = [
            bounds[0].min(*x),
            bounds[1].min(*y),
            bounds[2].max(*x),
            bounds[3].max(*y),
        ];
    }
    let outside = a[0].max(b[0]) < bounds[0] - near
        || a[0].min(b[0]) > bounds[2] + near
        || a[1].max(b[1]) < bounds[1] - near
        || a[1].min(b[1]) > bounds[3] + near;
    if outside {
        return false;
    }
    if stroke.len() == 1 {
        return segment_distance(a, b, stroke[0], stroke[0]) <= near;
    }
    stroke
        .windows(2)
        .any(|pair| segment_distance(a, b, pair[0], pair[1]) <= near)
}

/// The least distance between the segments `a0`–`a1` and `b0`–`b1`.
fn segment_distance(a0: [f32; 2], a1: [f32; 2], b0: [f32; 2], b1: [f32; 2]) -> f32 {
    let to_segment = |p: [f32; 2], s0: [f32; 2], s1: [f32; 2]| {
        let (dx, dy) = (s1[0] - s0[0], s1[1] - s0[1]);
        let length = dx * dx + dy * dy;
        let t = if length > 0. {
            (((p[0] - s0[0]) * dx + (p[1] - s0[1]) * dy) / length).clamp(0., 1.)
        } else {
            0.
        };
        (p[0] - s0[0] - t * dx).hypot(p[1] - s0[1] - t * dy)
    };
    let cross = |o: [f32; 2], p: [f32; 2], q: [f32; 2]| (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0]);
    let crossing = cross(a0, a1, b0) * cross(a0, a1, b1) < 0. && cross(b0, b1, a0) * cross(b0, b1, a1) < 0.;
    if crossing {
        return 0.;
    }
    to_segment(a0, b0, b1)
        .min(to_segment(a1, b0, b1))
        .min(to_segment(b0, a0, a1))
        .min(to_segment(b1, a0, a1))
}

/// A stroke through `points` as uniform Catmull-Rom curves, each span from one point to the next one cubic Bézier:
/// its two controls and its end. The curve passes through every point.
pub(super) fn curve(points: &[[f32; 2]]) -> Vec<[[f32; 2]; 3]> {
    let at = |n: usize| points[n.min(points.len() - 1)];
    (0..points.len().saturating_sub(1))
        .map(|n| {
            let (p0, p1, p2, p3) = (at(n.saturating_sub(1)), at(n), at(n + 1), at(n + 2));
            [
                [p1[0] + (p2[0] - p0[0]) / 6., p1[1] + (p2[1] - p0[1]) / 6.],
                [p2[0] - (p3[0] - p1[0]) / 6., p2[1] - (p3[1] - p1[1]) / 6.],
                p2,
            ]
        })
        .collect()
}

/// A stroke as a GPUI path `width` pixels wide, round at its ends and corners, each point placed by `at`.
pub(super) fn stroke_path(points: &[[f32; 2]], at: impl Fn([f32; 2]) -> Point<Pixels>, width: f32) -> Option<Path> {
    let first = *points.first()?;
    let mut builder = PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    }));
    builder.move_to(at(first));
    for [c1, c2, end] in curve(points) {
        builder.cubic_bezier_to(at(end), at(c1), at(c2));
    }
    builder.build().ok()
}

/// The ink's colour on a page of `theme`, as 0xRRGGBB: `PAGE_INK` recoloured as the page's own ink is.
pub(super) fn ink_colour(theme: Theme) -> u32 {
    let mut pixel = [(PAGE_INK >> 16) as u8, (PAGE_INK >> 8) as u8, PAGE_INK as u8, 255];
    theme.recolour(&mut pixel, false);
    (u32::from(pixel[0]) << 16) | (u32::from(pixel[1]) << 8) | u32::from(pixel[2])
}

/// The box of the page (points) the strokes cover, their width and a point around.
fn ink_rect(strokes: &Strokes, width: f32) -> [f32; 4] {
    let mut rect = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for [x, y] in strokes.iter().flatten() {
        rect = [rect[0].min(*x), rect[1].min(*y), rect[2].max(*x), rect[3].max(*y)];
    }
    let around = width / 2. + 1.;
    [
        (rect[0] - around).floor(),
        (rect[1] - around).floor(),
        (rect[2] + around).ceil(),
        (rect[3] + around).ceil(),
    ]
}

/// The tile a stroke belongs to: the one its box's centre is in.
fn tile_of(stroke: &[[f32; 2]]) -> Tile {
    let Some(first) = stroke.first() else {
        return (0, 0);
    };
    let mut bounds = [first[0], first[1], first[0], first[1]];
    for [x, y] in stroke {
        bounds = [
            bounds[0].min(*x),
            bounds[1].min(*y),
            bounds[2].max(*x),
            bounds[3].max(*y),
        ];
    }
    let tile = |low: f32, high: f32| ((low + high) / 2. / TILE).floor() as i32;
    (tile(bounds[0], bounds[2]), tile(bounds[1], bounds[3]))
}

/// A page's `strokes` split into chunks by tile, in tile order; a chunk whose strokes are those of one in `old` keeps
/// its `Arc`.
fn split(strokes: Strokes, width: f32, old: &[Chunk]) -> Vec<Chunk> {
    let mut tiles: std::collections::BTreeMap<Tile, Strokes> = std::collections::BTreeMap::new();
    for stroke in strokes {
        tiles.entry(tile_of(&stroke)).or_default().push(stroke);
    }
    tiles
        .into_iter()
        .map(|(tile, strokes)| {
            let same = old.iter().find(|chunk| chunk.tile == tile && *chunk.strokes == strokes);
            match same {
                Some(chunk) => Chunk {
                    rect: ink_rect(&chunk.strokes, width),
                    ..chunk.clone()
                },
                None => Chunk {
                    tile,
                    rect: ink_rect(&strokes, width),
                    strokes: Arc::new(strokes),
                },
            }
        })
        .collect()
}

/// The strokes drawn once into a transparent BGRA bitmap of the box `rect` (points) at `scale` pixels a point, in
/// `colour`: slow for many strokes, run it off the UI thread. Coverage is the alpha and the colour is one, so the
/// pixels need no premultiplying.
pub(super) fn draw_bitmap(
    strokes: &Strokes,
    width: f32,
    rect: [f32; 4],
    scale: f32,
    colour: u32,
) -> Option<Arc<RenderImage>> {
    use hayro::vello_cpu::color::palette::css::BLACK;
    use hayro::vello_cpu::kurbo::{self, BezPath, Cap, Join, Stroke};
    use hayro::vello_cpu::{Pixmap, RenderContext, Resources};
    let side = |from: f32, to: f32| ((to - from) * scale).ceil().clamp(1., 16_384.) as u16;
    let (wide, high) = (side(rect[0], rect[2]), side(rect[1], rect[3]));
    let mut context = RenderContext::new(wide, high);
    context.set_paint(BLACK);
    context.set_stroke(
        Stroke::new(f64::from(width * scale))
            .with_caps(Cap::Round)
            .with_join(Join::Round),
    );
    let at = |[x, y]: [f32; 2]| kurbo::Point::new(f64::from((x - rect[0]) * scale), f64::from((y - rect[1]) * scale));
    for stroke in strokes.iter().filter(|stroke| !stroke.is_empty()) {
        let mut path = BezPath::new();
        path.move_to(at(stroke[0]));
        for [c1, c2, end] in curve(stroke) {
            path.curve_to(at(c1), at(c2), at(end));
        }
        context.stroke_path(&path);
    }
    context.flush();
    let mut pixmap = Pixmap::new(wide, high);
    context.render(&mut pixmap, &mut Resources::default());
    let (red, green, blue) = ((colour >> 16) as u8, (colour >> 8) as u8, colour as u8);
    let mut pixels = pixmap.data_as_u8_slice().to_vec();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        *pixel = [blue, green, red, pixel[3]];
    }
    let buffer = ::image::RgbaImage::from_raw(u32::from(wide), u32::from(high), pixels)?;
    Some(Arc::new(RenderImage::new(vec![::image::Frame::new(buffer)])))
}

/// What a page paints of a chunk of its ink: the bitmap to show, if any, and the strokes it lacks, drawn as paths over
/// it. A fresh bitmap needs none; one missing the strokes drawn since needs those; one holding a stroke rubbed out
/// since is hidden, and the chunk's strokes are all paths until its new one comes.
fn choose<'a>(bitmap: Option<&'a Bitmap>, strokes: &'a Strokes) -> (Option<&'a Bitmap>, &'a [Vec<[f32; 2]>]) {
    match bitmap {
        Some(bitmap) if fits(bitmap, strokes) => (Some(bitmap), &strokes[bitmap.strokes.len()..]),
        _ => (None, strokes),
    }
}

/// Whether `bitmap` holds nothing but some first strokes of `strokes`.
fn fits(bitmap: &Bitmap, strokes: &Strokes) -> bool {
    std::ptr::eq(&*bitmap.strokes, strokes) || strokes.starts_with(&bitmap.strokes)
}

/// Where page `page` (from 0) is painted, and its size in points: on the canvas, in the laid-out document; one page at
/// a time, in the drawn sheets.
fn page_place(pdf: &PdfPages, page: usize) -> Option<(PagePlace, [f32; 2])> {
    if pdf.mode == ReadMode::OnePage {
        let (sheets, _) = pdf.drawn.as_ref()?;
        let sheet = sheets.iter().find(|sheet| sheet.page == page + 1)?;
        let place = PagePlace {
            page,
            origin: [sheet.left, 0.],
            scale: sheet.scale,
        };
        return Some((place, [sheet.size.0 / sheet.scale, sheet.size.1 / sheet.scale]));
    }
    let layout = pdf.canvas.as_ref()?.layout.as_ref()?;
    let [left, top, right, bottom] = *layout.pages.get(page)?;
    let place = PagePlace {
        page,
        origin: [left, top],
        scale: layout.scale,
    };
    Some((place, [(right - left) / layout.scale, (bottom - top) / layout.scale]))
}

/// Where the card of `id` is drawn, as a place for its own points (its top left the origin), and its size in points: a
/// card stuck on a page at its spot, a passage's at its offset from the passage's first line where it is found now
/// (`pdf_passages::card_at`, where the card is drawn), so the pen lands on the card the reader sees.
fn card_place(pdf: &PdfPages, id: &NoteId) -> Option<(PagePlace, [f32; 2])> {
    let note = pdf.notes.notes.as_ref()?.get(id)?;
    let card = note.card.as_ref()?;
    let at = match &note.kind {
        Kind::Spot { at } => *at,
        Kind::Passage(_) => super::pdf_passages::card_at(pdf, note)?,
        Kind::Desk { .. } | Kind::Ink { .. } => return None,
    };
    let (page, _) = page_place(pdf, at.page.checked_sub(1)?)?;
    let place = PagePlace {
        page: page.page,
        origin: page.at([at.x, at.y]),
        scale: page.scale,
    };
    Some((place, card.size))
}

fn target_place(pdf: &PdfPages, target: &Target) -> Option<(PagePlace, [f32; 2])> {
    match target {
        Target::Page(page) => page_place(pdf, page.checked_sub(1)?),
        Target::Card(id) => card_place(pdf, id),
    }
}

/// The window position of the top left of what the pages are painted in: the scrolled document, or one page at a
/// time's sheets.
fn container_origin(pdf: &PdfPages) -> Option<Point<Pixels>> {
    if pdf.mode == ReadMode::OnePage {
        return pdf.image_bounds.get().map(|bounds| bounds.origin);
    }
    let canvas = pdf.canvas.as_ref()?;
    let origin = canvas.view.get()?.origin;
    let (x, y) = canvas.scrolled();
    Some(point(origin.x - px(x), origin.y - px(y)))
}

/// The pointer at `position` (window pixels) in `target`'s points, kept on it; and the pixels a point there takes.
fn target_point(pdf: &PdfPages, target: &Target, position: Point<Pixels>) -> Option<([f32; 2], f32)> {
    let origin = container_origin(pdf)?;
    let (place, size) = target_place(pdf, target)?;
    let x = (f32::from(position.x - origin.x) - place.origin[0]) / place.scale;
    let y = (f32::from(position.y - origin.y) - place.origin[1]) / place.scale;
    Some(([x.clamp(0., size[0]), y.clamp(0., size[1])], place.scale))
}

/// The pages shown this frame (from 0), and their scale: the canvas's, or one page at a time's sheets.
fn shown_pages(pdf: &PdfPages) -> Vec<(usize, f32)> {
    if pdf.mode == ReadMode::OnePage {
        return pdf
            .drawn
            .iter()
            .flat_map(|(sheets, _)| sheets)
            .map(|sheet| (sheet.page.saturating_sub(1), sheet.scale))
            .collect();
    }
    let Some(canvas) = pdf.canvas.as_ref() else {
        return Vec::new();
    };
    let scale = canvas.layout.as_ref().map_or(1., |layout| layout.scale);
    canvas.shown.iter().map(|(page, ..)| (*page, scale)).collect()
}

/// A page's ink as painted: under the selection, the page's bitmap and the paths over it (the stroke being drawn
/// among them); over everything on the page while the Pen or the Eraser is in hand, the surface that takes the
/// pointer for them instead of selecting text.
pub(super) struct InkMarks {
    pub(super) ink: Vec<AnyElement>,
    pub(super) over: Vec<AnyElement>,
}

/// What page `page` (from 0) paints of each of its `chunks` this frame: the bitmap chosen for it, if it fits the
/// chunk's strokes as they are now, and the strokes it lacks as paths. Judged against the strokes at paint, so a stroke
/// rubbed out is never painted from a bitmap that still holds it.
fn shown_chunks<'a>(
    ink: &'a PdfInk,
    page: usize,
    chunks: &'a [Chunk],
) -> Vec<(Option<&'a Bitmap>, &'a [Vec<[f32; 2]>])> {
    chunks
        .iter()
        .map(|chunk| {
            let bitmap = ink
                .chosen
                .get(&(page, chunk.tile))
                .and_then(|key| ink.bitmaps.iter().find(|bitmap| bitmap.key == *key));
            choose(bitmap, &chunk.strokes)
        })
        .collect()
}

/// The hook for each page shown (`pdf_marks::paint_page`).
pub(super) fn paint_page(pdf: &PdfPages, notes: &Notes, place: PagePlace, cx: &mut Context<FileView>) -> InkMarks {
    let ink = &pdf.notes.ink;
    let file_page = place.file_page();
    let mut marks = InkMarks {
        ink: Vec::new(),
        over: Vec::new(),
    };
    let cached = ink
        .strokes
        .get(&file_page)
        .filter(|seen| seen.revision == notes.revision())
        .map(|seen| (seen.chunks.clone(), seen.width));
    let (chunks, width) = cached.unwrap_or_else(|| {
        let (strokes, width) = page_strokes(notes, file_page);
        (Arc::new(split(strokes, width, &[])), width)
    });
    let mut paths: Strokes = Vec::new();
    for (bitmap, lacking) in shown_chunks(ink, place.page, &chunks) {
        paths.extend_from_slice(lacking);
        if let Some(bitmap) = bitmap {
            let [left, top, right, bottom] = place.rect(bitmap.rect);
            marks.ink.push(
                img(ImageSource::Render(bitmap.image.clone()))
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(right - left))
                    .h(px(bottom - top))
                    .object_fit(ObjectFit::Fill)
                    .into_any_element(),
            );
        }
    }
    let live = ink.live.as_ref().filter(|live| live.target == Target::Page(file_page));
    paths.extend(live.map(|live| live.points.clone()));
    let drags_here = ink
        .dragging()
        .is_some_and(|target| drag_page(notes, target) == Some(file_page));
    if !paths.is_empty() || drags_here {
        let colour: Hsla = rgb(ink_colour(pdf.theme)).into();
        let this = drags_here.then(|| cx.entity().downgrade());
        marks.ink.push(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let at = |point: [f32; 2]| {
                        let [x, y] = place.at(point);
                        gpui_kit::point(bounds.origin.x + px(x), bounds.origin.y + px(y))
                    };
                    for stroke in &paths {
                        if let Some(path) = stroke_path(stroke, at, (width * place.scale).max(0.75)) {
                            window.paint_path(path, colour);
                        }
                    }
                    // A drag is the ink's wherever the pointer goes, off the page included; capture runs before any
                    // element's own listener. A move with the button up ends a drag whose release went elsewhere.
                    let Some(this) = this else {
                        return;
                    };
                    let moved = this.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase != DispatchPhase::Capture {
                            return;
                        }
                        let held = event.pressed_button == Some(MouseButton::Left);
                        let _ = moved.update(cx, |this, cx| this.ink_drag(event.position, held, cx));
                    });
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                            let _ = this.update(cx, |this, cx| this.ink_drag(event.position, false, cx));
                        }
                    });
                },
            )
            .absolute()
            .inset_0()
            .size_full()
            .into_any_element(),
        );
    }
    if matches!(pdf.notes.tool, MarkupTool::Pen | MarkupTool::Eraser)
        && let Some((place, size)) = page_place(pdf, place.page)
    {
        let [left, top, right, bottom] = place.rect([0., 0., size[0], size[1]]);
        let page = place.page;
        marks.over.push(
            div()
                .id(("pdf-ink-surface", page))
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(right - left))
                .h(px(bottom - top))
                .cursor(CursorStyle::Crosshair)
                // Text under the pen is not selected, nor its links previewed; the wheel still scrolls.
                .block_mouse_except_scroll()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.ink_press(page, event.position, window, cx);
                    }),
                )
                .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
                    if let Some(scale) = this.canvas_scale() {
                        this.zoom_canvas(Zoom::Scale(scale * (1. + event.delta)), Some(event.position), cx);
                    }
                }))
                .into_any_element(),
        );
    }
    marks
}

/// The page (from 1) a drag on `target` is on.
fn drag_page(notes: &Notes, target: &Target) -> Option<usize> {
    match target {
        Target::Page(page) => Some(*page),
        Target::Card(id) => notes.get(id)?.page(),
    }
}

/// The Pen and the Eraser, in the toolbar's markup slot: each a toggle, shown pressed while in hand.
pub(super) fn ink_tools(pdf: &PdfPages, palette: Palette, cx: &mut Context<FileView>) -> Vec<AnyElement> {
    let tool = |id: &'static str, icon: Lucide, label: &'static str, keys: &'static str, which: MarkupTool| {
        let on = pdf.notes.tool == which;
        icon_button(id, icon, palette)
            .debug_selector(move || id.into())
            .flex_none()
            .when(on, |button| button.bg(palette.menu_hover))
            .tip_icon_keys(label, keys)
            .on_click(cx.listener(move |this, _, window, cx| this.toggle_ink_tool(which, window, cx)))
            .into_any_element()
    };
    vec![
        tool("pdf-pen", Lucide::PenLine, "Pen", PEN_KEYS, MarkupTool::Pen),
        tool("pdf-eraser", Lucide::Eraser, "Eraser", ERASER_KEYS, MarkupTool::Eraser),
    ]
}

/// The Pen, the Eraser and ⌘Z on a page that has the keys.
pub(super) fn with_ink_keys<E: InteractiveElement>(element: E, cx: &mut Context<FileView>) -> E {
    element
        .on_action(cx.listener(|this, _: &PdfPenTool, window, cx| this.toggle_ink_tool(MarkupTool::Pen, window, cx)))
        .on_action(
            cx.listener(|this, _: &PdfEraserTool, window, cx| this.toggle_ink_tool(MarkupTool::Eraser, window, cx)),
        )
        .on_action(cx.listener(|this, _: &UndoPdfInk, _, cx| {
            if !this.undo_ink(cx) {
                cx.propagate();
            }
        }))
}

/// Over a card typed in, while the Pen or the Eraser is in hand: the surface that takes the pointer for the card's own
/// ink instead of its words or a drag, and the stroke being drawn on it. Drawn inside the card (`pdf_cards::card`), in
/// the card's own points at `scale`, over its words and ink.
pub(super) fn card_surface(pdf: &PdfPages, note: &Note, scale: f32, cx: &mut Context<FileView>) -> Option<AnyElement> {
    let tool = pdf.notes.tool;
    if !matches!(tool, MarkupTool::Pen | MarkupTool::Eraser) || pdf.notes.editing() != Some(&note.id) {
        return None;
    }
    let id = note.id.clone();
    let live = pdf
        .notes
        .ink
        .live
        .as_ref()
        .filter(|live| live.target == Target::Card(id.clone()))
        .map(|live| live.points.clone());
    let width = note.card.as_ref().map_or(PEN_WIDTH, |card| card.ink.width);
    let colour: Hsla = rgb(CARD_INK).into();
    let name = SharedString::from(format!("pdf-note-ink-{}", id.0));
    Some(
        div()
            .id(name.clone())
            .debug_selector(move || name.to_string())
            .absolute()
            .inset_0()
            .cursor(CursorStyle::Crosshair)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.ink_press_on(Target::Card(id.clone()), event.position, window, cx);
                }),
            )
            .children(live.map(|points| {
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let at = |[x, y]: [f32; 2]| {
                            gpui_kit::point(bounds.origin.x + px(x * scale), bounds.origin.y + px(y * scale))
                        };
                        if let Some(path) = stroke_path(&points, at, (width * scale).max(0.75)) {
                            window.paint_path(path, colour);
                        }
                    },
                )
                .absolute()
                .inset_0()
                .size_full()
            }))
            .into_any_element(),
    )
}

impl FileView {
    /// Take up the Pen or the Eraser, or put it down when it is in hand, as any markup tool; a stroke being drawn is
    /// dropped.
    pub(super) fn toggle_ink_tool(&mut self, tool: MarkupTool, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_ink(cx);
        self.toggle_markup_tool(tool, window, cx);
    }

    fn canvas_scale(&self) -> Option<f32> {
        match &self.state {
            State::Ready {
                body: Body::Pdf(pdf), ..
            } if pdf.mode != ReadMode::OnePage => Some(pdf.canvas.as_ref()?.layout.as_ref()?.scale),
            _ => None,
        }
    }

    /// A press on page `page` (from 0) with the Pen or the Eraser in hand: a stroke starts there, or the eraser rubs out
    /// what it touches.
    pub(super) fn ink_press(
        &mut self,
        page: usize,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ink_press_on(Target::Page(page + 1), position, window, cx);
    }

    /// A press on `target` (a page, or a card typed in) with the Pen or the Eraser in hand.
    pub(super) fn ink_press_on(
        &mut self,
        target: Target,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        // On a page the keys go to it; on a card typed in, its words keep them.
        if matches!(target, Target::Page(_))
            && let Some(focus) = &pdf.focus
        {
            window.focus(focus, cx);
        }
        let Some((at, scale)) = target_point(pdf, &target, position) else {
            return;
        };
        match pdf.notes.tool {
            MarkupTool::Pen => pdf.notes.ink.live = Some(Live::new(target, at, cx.background_executor().now())),
            MarkupTool::Eraser => {
                let Some(notes) = pdf.notes.notes.as_mut() else {
                    return;
                };
                let removed = erase(notes, &target, at, at, ERASER_REACH / scale);
                pdf.notes.ink.erasing = Some(Erasing {
                    target,
                    last: at,
                    removed,
                });
            }
            _ => return,
        }
        cx.notify();
    }

    /// The pointer moved while the Pen or the Eraser drags (`held`), or the button went up: a stroke ends and is kept,
    /// the eraser's strokes rubbed out go back with ⌘Z.
    pub(super) fn ink_drag(&mut self, position: Point<Pixels>, held: bool, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let target = match pdf.notes.ink.dragging() {
            Some(target) => target.clone(),
            None => return,
        };
        let now = cx.background_executor().now();
        if let Some((at, scale)) = target_point(pdf, &target, position) {
            if let Some(live) = pdf.notes.ink.live.as_mut() {
                live.add(at, now, MIN_STEP / scale);
                if !held {
                    live.release(at, MIN_STEP / scale);
                }
            } else if let (Some(erasing), Some(notes)) = (pdf.notes.ink.erasing.as_mut(), pdf.notes.notes.as_mut()) {
                let removed = erase(notes, &target, erasing.last, at, ERASER_REACH / scale);
                erasing.removed.extend(removed);
                erasing.last = at;
            }
        }
        if !held {
            self.end_ink_drag(cx);
        }
        cx.notify();
    }

    /// The drag ends: the stroke is kept on its target, or what the eraser rubbed out is one change for ⌘Z.
    fn end_ink_drag(&mut self, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let ink = &mut pdf.notes.ink;
        let change = if let Some(live) = ink.live.take() {
            let (target, stroke) = live.finished();
            let Some(notes) = pdf.notes.notes.as_mut() else {
                return;
            };
            if add_stroke(notes, &target, stroke.clone()).is_err() {
                log::warn!("the PDF's notes are full: a stroke was not kept");
                return;
            }
            Undo::Drew(target, stroke)
        } else if let Some(erasing) = ink.erasing.take() {
            if erasing.removed.is_empty() {
                return;
            }
            Undo::Erased(erasing.target, erasing.removed)
        } else {
            return;
        };
        if ink.undo.len() >= MOST_UNDO {
            ink.undo.remove(0);
        }
        ink.undo.push(change);
        self.notes_changed(cx);
    }

    /// Escape while the Pen or the Eraser drags: the stroke is dropped, or what the eraser rubbed out goes back.
    /// Answers whether one was dragging.
    pub(super) fn cancel_ink(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(pdf) = self.pdf_mut() else {
            return false;
        };
        let ink = &mut pdf.notes.ink;
        if ink.live.take().is_some() {
            cx.notify();
            return true;
        }
        let Some(erasing) = ink.erasing.take() else {
            return false;
        };
        if !erasing.removed.is_empty()
            && let Some(notes) = pdf.notes.notes.as_mut()
        {
            put_back(notes, &erasing.target, erasing.removed);
            self.notes_changed(cx);
        }
        cx.notify();
        true
    }

    /// ⌘Z: take back the last stroke drawn, or put back the strokes last rubbed out. Answers whether there was one.
    pub(super) fn undo_ink(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(pdf) = self.pdf_mut() else {
            return false;
        };
        if pdf.notes.ink.live.is_some() || pdf.notes.ink.erasing.is_some() {
            return false;
        }
        let (Some(change), Some(notes)) = (pdf.notes.ink.undo.pop(), pdf.notes.notes.as_mut()) else {
            return false;
        };
        match change {
            Undo::Drew(target, stroke) => take_off(notes, &target, &stroke),
            Undo::Erased(target, removed) => put_back(notes, &target, removed),
        }
        self.notes_changed(cx);
        true
    }

    /// Before a frame: for each page shown with ink, show the bitmap drawn for its zoom bucket and theme, else the
    /// nearest one it has meanwhile, and ask for the one it lacks, drawn off the UI thread. A bitmap no page shows (its
    /// page scrolled away, another theme, a fresher one shown) is freed from the GPU now, with the window.
    pub(super) fn prepare_pdf_ink(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ratio = window.scale_factor();
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let shown = shown_pages(pdf);
        let theme = pdf.theme;
        let read = Arc::as_ptr(&pdf.bytes) as usize;
        let ink = &mut pdf.notes.ink;
        ink.frame += 1;
        ink.chosen.clear();
        let mut asks = Vec::new();
        if let Some(notes) = pdf.notes.notes.as_ref() {
            for (page, scale) in shown {
                let (chunks, width) = ink.chunks_of(notes, page + 1);
                for chunk in chunks.iter() {
                    let strokes = &chunk.strokes;
                    let rect = chunk.rect;
                    let bucket = capped_bucket((rect[2] - rect[0], rect[3] - rect[1]), scale * ratio);
                    let key = InkKey {
                        key: Key { page, bucket, theme },
                        tile: chunk.tile,
                    };
                    let fresh = ink
                        .bitmaps
                        .iter()
                        .position(|bitmap| bitmap.key == key && Arc::ptr_eq(&bitmap.strokes, strokes));
                    // Meanwhile: the same chunk in the same theme whose strokes are still the chunk's (or its first
                    // ones, the rest drawn as paths), the same strokes first, then the nearest bucket. A bitmap
                    // holding a stroke since rubbed out stands in for nothing: it is let go.
                    let stand_in = || {
                        ink.bitmaps
                            .iter()
                            .enumerate()
                            .filter(|(_, bitmap)| {
                                bitmap.key.key.page == page
                                    && bitmap.key.key.theme == theme
                                    && bitmap.key.tile == chunk.tile
                                    && fits(bitmap, strokes)
                            })
                            .min_by_key(|(_, bitmap)| {
                                (
                                    !Arc::ptr_eq(&bitmap.strokes, strokes),
                                    (bitmap.key.key.bucket - bucket).abs(),
                                )
                            })
                            .map(|(n, _)| n)
                    };
                    if let Some(n) = fresh.or_else(stand_in) {
                        ink.bitmaps[n].used = ink.frame;
                        ink.chosen.insert((page, chunk.tile), ink.bitmaps[n].key);
                    }
                    if fresh.is_none() && !ink.building.contains_key(&(page, chunk.tile)) {
                        asks.push((key, rect, strokes.clone(), width));
                    }
                }
            }
        }
        let frame = ink.frame;
        let mut gone = std::mem::take(&mut ink.retired);
        let (kept, left): (Vec<Bitmap>, Vec<Bitmap>) = std::mem::take(&mut ink.bitmaps)
            .into_iter()
            .partition(|bitmap| bitmap.used == frame);
        ink.bitmaps = kept;
        gone.extend(left.into_iter().map(|bitmap| bitmap.image));
        for (key, rect, strokes, width) in asks {
            ink.turn += 1;
            let turn = ink.turn;
            let id = (key.key.page, key.tile);
            ink.building.insert(id, turn);
            let colour = ink_colour(theme);
            let drawn = strokes.clone();
            let drawing = cx
                .background_executor()
                .spawn(async move { draw_bitmap(&drawn, width, rect, bucket_scale(key.key.bucket), colour) });
            cx.spawn(async move |this, cx| {
                let image = drawing.await;
                let _ = this.update(cx, |this, cx| {
                    // Only the PDF it was asked for, and the latest asked for its chunk.
                    let Some(pdf) = this.pdf_mut().filter(|pdf| Arc::as_ptr(&pdf.bytes) as usize == read) else {
                        return;
                    };
                    let ink = &mut pdf.notes.ink;
                    if ink.building.get(&id) != Some(&turn) {
                        return;
                    }
                    ink.building.remove(&id);
                    if let Some(image) = image {
                        if let Some(old) = ink.bitmaps.iter().position(|bitmap| bitmap.key == key) {
                            let old = ink.bitmaps.remove(old);
                            ink.retired.push(old.image);
                        }
                        ink.bitmaps.push(Bitmap {
                            key,
                            rect,
                            image,
                            strokes,
                            used: 0,
                        });
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        for image in gone {
            free_image(image, Some(&mut *window), cx);
        }
    }
}

#[cfg(test)]
#[path = "pdf_ink_tests.rs"]
mod tests;
