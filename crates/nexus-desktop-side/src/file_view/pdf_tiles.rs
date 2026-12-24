//! Sharp pages past the size cap, as tiles. A page drawn whole at the zoom asked for would pass `MAX_PIXELS`
//! (`capped_bucket`), so the canvas draws it a step or more smaller and the GPU scales it up, soft. Past that cap, and
//! only in the continuous column, the pages in view are also drawn as a grid of `TILE` px squares at the true bucket:
//! those near the view are asked for from the render thread (`Job::Tile`), and paint over the capped drawing, which
//! stays under them, so a page is never blank while its tiles come. Below the cap nothing here asks for anything.
//!
//! Each tile's edges lie on device pixels, and neighbours share one edge, so the grid has no seams. A tile that scrolls
//! beyond `KEEP` of the view is let go; the rest are counted under the reader's cap as `Holder::Tiles`, those in view
//! never let go for it and those around it the farthest first (`pdf_memory.rs`). Tiles are asked for only while they
//! fit under the cap with the pages, nearest the view first.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use gpui_kit::RenderImage;

use super::super::pdf_engine::{Engine, TILE, TileKey, bucket, bucket_scale, capped_bucket, page_pixels, tile_pixels};
use super::super::pdf_layout::Layout;
use super::pdf_memory::{self, Held, Holder, Rank, Slot};
use crate::pdf_theme::Theme;

/// How far past the view's edge a tile is asked for, in logical pixels: a short scroll finds the next ones drawn.
const ASK: f32 = 400.;

/// How far past the view's edge a drawn tile is kept, in logical pixels: scrolling back and forth over the edge of what
/// is asked for does not draw the same tiles again.
pub(super) const KEEP: f32 = 1200.;

/// A tile the view may want: its key, bytes once drawn, where it lies in the document (`[left, top, right, bottom]`,
/// logical pixels) and how far that is from the view (0 when they meet).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Candidate {
    pub key: TileKey,
    pub bytes: usize,
    pub rect: [f32; 4],
    pub distance: f32,
}

/// Where the view is and what it shows, for the tiles to ask for.
pub(super) struct Frame<'a> {
    pub layout: &'a Layout,
    pub sizes: &'a [(f32, f32)],
    /// The pages on screen.
    pub in_view: Range<usize>,
    /// The view in the document: its scroll and its size, logical pixels.
    pub scroll: (f32, f32),
    pub view: (f32, f32),
    /// Device pixels to a logical pixel.
    pub ratio: f32,
    pub theme: Theme,
    /// The bytes tiles may take this frame: the room under the cap less the pages'.
    pub room: usize,
}

/// A tile on its page, to paint.
pub(super) struct Placed {
    pub rect: [f32; 4],
    pub image: Arc<RenderImage>,
}

/// A tile drawn, and how far it was from the view at the last frame.
struct Drawn {
    image: Arc<RenderImage>,
    distance: f32,
}

/// The tiles of one canvas: those drawn, those asked for, and those to paint this frame.
#[derive(Default)]
pub(super) struct Tiles {
    drawn: HashMap<TileKey, Drawn>,
    /// The tiles asked for this frame, with their bytes.
    wanted: Vec<(TileKey, usize)>,
    /// Whether the render thread was told to want some: it is told again once there are none.
    asking: bool,
    /// Tiles that came back undrawn though wanted: not asked for again until they leave the plan.
    failed: HashSet<TileKey>,
    pub shown: Vec<Placed>,
}

/// The device pixel nearest `value` logical pixels, back in logical pixels.
fn snap(value: f32, ratio: f32) -> f32 {
    (value * ratio).round() / ratio
}

/// The edge before tile `i` along a page's side, logical pixels: `origin` the side's start, `end` its end, `k` logical
/// pixels to a pixel of the tile grid, `total` the page's side in grid pixels. The last tile ends on the page's edge;
/// one tile's end is the next one's start, the same number, so they never part or overlap.
fn edge(origin: f32, end: f32, k: f32, i: u32, total: u32, ratio: f32) -> f32 {
    if i.saturating_mul(TILE) >= total {
        snap(end, ratio)
    } else {
        snap(origin + (i * TILE) as f32 * k, ratio)
    }
}

/// How far the span `[from, to]` is from `[low, high]`: 0 where they meet.
fn apart(from: f32, to: f32, low: f32, high: f32) -> f32 {
    (low - to).max(from - high).max(0.)
}

/// Whether tiles draw for a page of `size` points at `pixels_per_point`: only where its whole page would be capped.
pub(super) fn tiled(size: (f32, f32), pixels_per_point: f32) -> bool {
    bucket(pixels_per_point) > capped_bucket(size, pixels_per_point)
}

/// Every tile within `KEEP` of the view over the pages on screen that draw tiled, the nearest first.
pub(super) fn plan(frame: &Frame) -> Vec<Candidate> {
    let layout = frame.layout;
    let (x, y) = frame.scroll;
    let view = [x, y, x + frame.view.0, y + frame.view.1];
    let mut found = Vec::new();
    for page in frame.in_view.clone() {
        let size = frame.sizes[page];
        let asked = layout.scale * frame.ratio;
        if !tiled(size, asked) {
            continue;
        }
        let bucket = bucket(asked);
        let scale = bucket_scale(bucket);
        let pixels = page_pixels(size, bucket);
        let [left, top, right, bottom] = layout.pages[page];
        // Logical pixels to a pixel of the page drawn whole at the bucket.
        let (kx, ky) = ((right - left) / (size.0 * scale), (bottom - top) / (size.1 * scale));
        let (cols, rows) = (pixels.0.div_ceil(TILE), pixels.1.div_ceil(TILE));
        if cols > u32::from(u16::MAX) || rows > u32::from(u16::MAX) {
            continue;
        }
        // The columns and rows within `KEEP` of the view.
        let span = |origin: f32, k: f32, count: u32, low: f32, high: f32| -> Range<u32> {
            let side = k * TILE as f32;
            let first = ((low - KEEP - origin) / side).floor().max(0.) as u32;
            let last = (((high + KEEP - origin) / side).floor().max(-1.) + 1.) as u32;
            first.min(count)..last.min(count)
        };
        for row in span(top, ky, rows, view[1], view[3]) {
            for col in span(left, kx, cols, view[0], view[2]) {
                let Some((wide, high)) = tile_pixels(pixels, col, row) else {
                    continue;
                };
                let rect = [
                    edge(left, right, kx, col, pixels.0, frame.ratio),
                    edge(top, bottom, ky, row, pixels.1, frame.ratio),
                    edge(left, right, kx, col + 1, pixels.0, frame.ratio),
                    edge(top, bottom, ky, row + 1, pixels.1, frame.ratio),
                ];
                let distance =
                    apart(rect[0], rect[2], view[0], view[2]).hypot(apart(rect[1], rect[3], view[1], view[3]));
                if distance > KEEP {
                    continue;
                }
                found.push(Candidate {
                    key: TileKey {
                        page,
                        bucket,
                        theme: frame.theme,
                        col: col as u16,
                        row: row as u16,
                    },
                    bytes: wide as usize * high as usize * 4,
                    rect,
                    distance,
                });
            }
        }
    }
    found.sort_by(|a, b| {
        a.distance
            .total_cmp(&b.distance)
            .then((a.key.page, a.key.row, a.key.col).cmp(&(b.key.page, b.key.row, b.key.col)))
    });
    found
}

impl Tiles {
    /// A frame: work out the tiles the view needs, ask the render thread for those not drawn that fit in `room`, and
    /// set what paints. Answers the images let go (tiles that left the view), to be freed. With `plan` empty (no page
    /// is past the cap) it does nothing but let go of what is left.
    pub(super) fn prepare(&mut self, engine: &mut Engine, frame: &Frame) -> Vec<Arc<RenderImage>> {
        let plan = plan(frame);
        let mut gone = Vec::new();
        // Beyond `KEEP`, or no longer at the bucket or theme asked: let go.
        let keep: Vec<TileKey> = plan.iter().map(|candidate| candidate.key).collect();
        let off: Vec<TileKey> = self.drawn.keys().filter(|key| !keep.contains(key)).copied().collect();
        for key in off {
            gone.extend(self.drawn.remove(&key).map(|drawn| drawn.image));
        }
        for candidate in &plan {
            if let Some(drawn) = self.drawn.get_mut(&candidate.key) {
                drawn.distance = candidate.distance;
            }
        }
        // Asked for while they fit, the nearest first: drawn ones count too.
        let mut taken = 0;
        self.wanted = plan
            .iter()
            .filter(|candidate| candidate.distance <= ASK)
            .filter(|candidate| {
                let fits = taken + candidate.bytes <= frame.room;
                if fits {
                    taken += candidate.bytes;
                }
                fits
            })
            .map(|candidate| (candidate.key, candidate.bytes))
            .collect();
        self.failed.retain(|key| keep.contains(key));
        let missing: Vec<TileKey> = self
            .wanted
            .iter()
            .map(|(key, _)| *key)
            .filter(|key| !self.drawn.contains_key(key) && !self.failed.contains(key))
            .collect();
        if !missing.is_empty() || self.asking {
            engine.want_tiles(&missing);
        }
        self.asking = !missing.is_empty();
        self.shown = plan
            .iter()
            .filter_map(|candidate| {
                Some(Placed {
                    rect: candidate.rect,
                    image: self.drawn.get(&candidate.key)?.image.clone(),
                })
            })
            .collect();
        gone
    }

    /// A tile came back from the render thread (None: skipped). Answers an image to free: one drawn again, or one that
    /// is no longer wanted.
    pub(super) fn answered(
        &mut self,
        engine: &mut Engine,
        key: TileKey,
        image: Option<Arc<RenderImage>>,
    ) -> Option<Arc<RenderImage>> {
        engine.settle_tile(key);
        let wanted = self.wanted.iter().any(|(wanted, _)| *wanted == key);
        let Some(image) = image else {
            // Wanted and still not drawn: it failed (the render thread skips only tiles no longer wanted). Not asked
            // for again while it stays in the plan, or the render thread would draw it again every frame.
            if wanted {
                self.failed.insert(key);
            }
            return None;
        };
        if !wanted {
            return Some(image);
        }
        let distance = 0.;
        self.drawn.insert(key, Drawn { image, distance }).map(|old| old.image)
    }

    /// The bytes of the tiles asked for and not back yet.
    pub(super) fn pending(&self) -> usize {
        self.wanted
            .iter()
            .filter(|(key, _)| !self.drawn.contains_key(key))
            .map(|(_, bytes)| bytes)
            .sum()
    }

    /// Every tile held, for the cap (`pdf_memory.rs`): in view never let go for it, around it the farthest first; all
    /// off screen when `off` (one page at a time, a view not on screen).
    pub(super) fn held(&self, off: bool) -> Vec<Held> {
        self.drawn
            .iter()
            .map(|(key, drawn)| {
                // In view and still asked for: a tile the room no longer fits may go for the cap like any around it.
                let wanted = self.wanted.iter().any(|(wanted, _)| wanted == key);
                let (rank, order) = if off {
                    (Rank::Off, 0)
                } else if drawn.distance <= 0. && wanted {
                    (Rank::Visible, 0)
                } else {
                    // The farthest goes first: the lower order.
                    (Rank::Ahead, u64::MAX - drawn.distance as u64)
                };
                Held {
                    slot: Slot::Tile(*key),
                    holder: Holder::Tiles,
                    bytes: pdf_memory::bytes(&drawn.image),
                    rank,
                    order,
                }
            })
            .collect()
    }

    /// Let go of the tile `key` for the cap, to be freed: off the paint too, so nothing paints it after.
    pub(super) fn let_go(&mut self, engine: &mut Engine, key: TileKey) -> Option<Arc<RenderImage>> {
        let drawn = self.drawn.remove(&key)?;
        engine.settle_tile(key);
        self.shown.retain(|placed| !Arc::ptr_eq(&placed.image, &drawn.image));
        Some(drawn.image)
    }

    /// Let go of every tile not drawn in `theme`: the page theme changed.
    pub(super) fn retheme(&mut self, theme: Theme) -> Vec<Arc<RenderImage>> {
        self.shown.clear();
        // Tiles of the other theme still on the render thread are not kept when they come back.
        self.wanted.retain(|(key, _)| key.theme == theme);
        self.failed.clear();
        let old: Vec<TileKey> = self.drawn.keys().filter(|key| key.theme != theme).copied().collect();
        old.into_iter()
            .filter_map(|key| self.drawn.remove(&key).map(|drawn| drawn.image))
            .collect()
    }

    /// Let go of every tile, to be freed; the render thread stops drawing those asked for.
    pub(super) fn take_images(&mut self, engine: &mut Engine) -> Vec<Arc<RenderImage>> {
        if !self.wanted.is_empty() || self.asking {
            engine.want_tiles(&[]);
        }
        self.asking = false;
        self.shown.clear();
        self.wanted.clear();
        self.failed.clear();
        self.drawn.drain().map(|(_, drawn)| drawn.image).collect()
    }

    /// The tiles drawn.
    #[cfg(test)]
    pub(super) fn drawn_keys(&self) -> Vec<TileKey> {
        self.drawn.keys().copied().collect()
    }

    /// The tiles asked for this frame.
    #[cfg(test)]
    pub(super) fn wanted_keys(&self) -> Vec<TileKey> {
        self.wanted.iter().map(|(key, _)| *key).collect()
    }

    /// The tiles drawn, as images.
    #[cfg(test)]
    pub(super) fn images(&self) -> Vec<Arc<RenderImage>> {
        self.drawn.values().map(|drawn| drawn.image.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame<'a>(layout: &'a Layout, sizes: &'a [(f32, f32)], scroll: f32, ratio: f32) -> Frame<'a> {
        Frame {
            layout,
            sizes,
            in_view: layout.visible(scroll, scroll + 800.),
            scroll: (0., scroll),
            view: (640., 800.),
            ratio,
            theme: Theme::Light,
            room: usize::MAX,
        }
    }

    #[test]
    fn tiles_are_planned_only_where_a_page_would_be_capped() {
        let sizes = vec![(612., 792.); 4];
        // A Letter page is 7.8 MP at 4 px a point (200% on a 2x screen): the last it draws whole.
        let ordinary = Layout::new(&sizes, 2., false, 640.);
        assert!(
            plan(&frame(&ordinary, &sizes, 0., 2.)).is_empty(),
            "200% on a 2x screen"
        );
        let fitted = Layout::new(&sizes, 1., false, 640.);
        assert!(plan(&frame(&fitted, &sizes, 0., 2.)).is_empty(), "100% on a 2x screen");
        assert!(
            plan(&frame(&Layout::new(&sizes, 4., false, 640.), &sizes, 0., 1.)).is_empty(),
            "400% on a 1x screen"
        );
        let borderline = Layout::new(&sizes, 2.5, false, 640.);
        assert!(
            !plan(&frame(&borderline, &sizes, 0., 2.)).is_empty(),
            "250% on a 2x screen"
        );
        let zoomed = Layout::new(&sizes, 4., false, 640.);
        assert!(!plan(&frame(&zoomed, &sizes, 0., 2.)).is_empty(), "400% on a 2x screen");
        assert!(tiled((612., 792.), 8.) && !tiled((612., 792.), 4.));
    }

    #[test]
    fn the_tiles_cover_the_view_with_no_seam_or_overlap_on_device_pixels() {
        let sizes = vec![(612., 792.); 3];
        for ratio in [1., 2., 3.] {
            let layout = Layout::new(&sizes, 6., false, 640.);
            let scroll = 3000.;
            let plan = plan(&frame(&layout, &sizes, scroll, ratio));
            let page = plan[0].key.page;
            let mut tiles: Vec<&Candidate> = plan.iter().filter(|tile| tile.key.page == page).collect();
            tiles.sort_by_key(|tile| (tile.key.row, tile.key.col));
            for tile in &tiles {
                for edge in tile.rect {
                    assert!(
                        (edge * ratio - (edge * ratio).round()).abs() < 1e-3,
                        "{edge} at {ratio}x"
                    );
                }
                assert!(tile.rect[2] > tile.rect[0] && tile.rect[3] > tile.rect[1], "{tile:?}");
            }
            // Neighbours share their edge, exactly.
            let mut neighbours = 0;
            for a in &tiles {
                for b in &tiles {
                    if a.key.row == b.key.row && b.key.col == a.key.col + 1 {
                        assert_eq!(a.rect[2], b.rect[0], "{:?} then {:?}", a.key, b.key);
                        assert_eq!((a.rect[1], a.rect[3]), (b.rect[1], b.rect[3]));
                        neighbours += 1;
                    }
                    if a.key.col == b.key.col && b.key.row == a.key.row + 1 {
                        assert_eq!(a.rect[3], b.rect[1], "{:?} over {:?}", a.key, b.key);
                        assert_eq!((a.rect[0], a.rect[2]), (b.rect[0], b.rect[2]));
                        neighbours += 1;
                    }
                }
            }
            assert!(neighbours > 0, "a grid of more than one tile");
            // Every point of the view on this page is in one tile.
            let [left, top, right, bottom] = layout.pages[page];
            let (x0, x1) = (left.max(0.), right.min(640.));
            let (y0, y1) = (top.max(scroll), bottom.min(scroll + 800.));
            let mut y = y0 + 0.25;
            while y < y1 {
                let mut x = x0 + 0.25;
                while x < x1 {
                    let inside = tiles
                        .iter()
                        .filter(|tile| tile.rect[0] <= x && x < tile.rect[2] && tile.rect[1] <= y && y < tile.rect[3])
                        .count();
                    assert_eq!(inside, 1, "({x}, {y}) at {ratio}x");
                    x += 37.;
                }
                y += 41.;
            }
        }
    }

    #[test]
    fn the_nearest_tiles_come_first_and_those_beyond_keep_are_not_planned() {
        let sizes = vec![(612., 792.); 2];
        let layout = Layout::new(&sizes, 8., false, 640.);
        let plan = plan(&frame(&layout, &sizes, 2000., 2.));
        assert!(plan.windows(2).all(|pair| pair[0].distance <= pair[1].distance));
        assert!(plan[0].distance == 0. && plan.iter().all(|tile| tile.distance <= KEEP));
        // Two pages of 10 by 13 tiles each at 16 px a point.
        assert!(plan.len() < 2 * 10 * 13 / 2, "not the whole of them: {}", plan.len());
    }
}
