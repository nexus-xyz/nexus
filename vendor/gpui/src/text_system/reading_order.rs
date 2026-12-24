//! Nexus: rows for a line with right-to-left text, in reading order.
//!
//! The rest of the text system takes a wrapped line as glyphs from left to right, cut into rows at some of them. In
//! right-to-left text the first word is the rightmost, so rows cut that way read from the last to the first. Worse, a
//! shaper can give a right-to-left paragraph from right to left, and then no row ends: the text runs out of its column.
//!
//! So a line with right-to-left text is cut into rows by its text, and its glyphs are laid out again row by row, each row
//! from left to right. Painting and hit testing then work as they do for any other line.
//!
//! `apps/web/src/reading_order_tests.rs` tests this with real fonts.

use super::{LineLayout, LineWrapper, ShapedGlyphs, ShapedRun, WrapBoundary, WrappedLineLayout};
use crate::{Pixels, Point, point, px};
use smallvec::SmallVec;

/// Glyphs that draw one piece of text and stay together.
struct Cluster {
    index: usize,
    x: Pixels,
    width: Pixels,
    /// Each glyph's run and place in it.
    glyphs: SmallVec<[(usize, usize); 2]>,
    row: usize,
}

impl LineLayout {
    /// The clusters from left to right. None when the line reads from left to right as it is.
    fn reordered_clusters(&self) -> Option<Vec<Cluster>> {
        let mut clusters: Vec<Cluster> = Vec::new();
        let mut reordered = false;
        for (run_ix, run) in self.runs.iter().enumerate() {
            for (glyph_ix, glyph) in run.glyphs.iter().enumerate() {
                match clusters.last_mut() {
                    Some(last) if last.index == glyph.index => {
                        last.x = last.x.min(glyph.position.x);
                        last.glyphs.push((run_ix, glyph_ix));
                    }
                    last => {
                        reordered |= last.is_some_and(|last| last.index > glyph.index || last.x > glyph.position.x);
                        clusters.push(Cluster {
                            index: glyph.index,
                            x: glyph.position.x,
                            width: px(0.),
                            glyphs: SmallVec::from_slice(&[(run_ix, glyph_ix)]),
                            row: 0,
                        });
                    }
                }
            }
        }
        if !reordered {
            return None;
        }
        clusters.sort_by(|a, b| f32::from(a.x).total_cmp(&f32::from(b.x)));
        let mut end = self.width;
        for cluster in clusters.iter_mut().rev() {
            cluster.width = (end - cluster.x).max(px(0.));
            end = cluster.x;
        }
        Some(clusters)
    }

    /// This line's glyphs row by row, and where each row but the first starts. None when the line fits, or has no
    /// right-to-left text.
    pub(super) fn rows_in_reading_order(
        &self,
        text: &str,
        wrap_width: Pixels,
        max_lines: Option<usize>,
    ) -> Option<(LineLayout, SmallVec<[WrapBoundary; 1]>)> {
        if self.width <= wrap_width {
            return None;
        }
        let mut clusters = self.reordered_clusters()?;
        let rows = assign_rows(&mut clusters, text, wrap_width, max_lines);

        let mut by_row: Vec<Vec<&Cluster>> = (0..rows).map(|_| Vec::new()).collect();
        for cluster in &clusters {
            by_row[cluster.row].push(cluster);
        }
        let mut runs: Vec<ShapedRun> = Vec::new();
        let mut boundaries = SmallVec::new();
        let mut x = px(0.);
        for (row, clusters) in by_row.into_iter().enumerate() {
            let first_run = runs.len();
            if row > 0 {
                boundaries.push(WrapBoundary {
                    run_ix: first_run,
                    glyph_ix: 0,
                });
            }
            for cluster in clusters {
                for &(run_ix, glyph_ix) in &cluster.glyphs {
                    let font_id = self.runs[run_ix].font_id;
                    let mut glyph = self.runs[run_ix].glyphs[glyph_ix].clone();
                    glyph.position.x += x - cluster.x;
                    if runs.len() == first_run || runs.last().is_none_or(|run| run.font_id != font_id) {
                        runs.push(ShapedRun {
                            font_id,
                            glyphs: ShapedGlyphs::default(),
                        });
                    }
                    if let Some(run) = runs.last_mut() {
                        run.glyphs.push(glyph);
                    }
                }
                x += cluster.width;
            }
        }
        let layout = LineLayout {
            font_size: self.font_size,
            width: x,
            ascent: self.ascent,
            descent: self.descent,
            runs,
            len: self.len,
        };
        Some((layout, boundaries))
    }
}

/// Fills rows in the order of the text, and returns how many there are. A space may hang past the end of its row.
fn assign_rows(clusters: &mut [Cluster], text: &str, wrap_width: Pixels, max_lines: Option<usize>) -> usize {
    let breaks: Vec<usize> = LineWrapper::break_indices(text).collect();
    let mut by_text: Vec<&mut Cluster> = clusters.iter_mut().collect();
    by_text.sort_by_key(|cluster| cluster.index);
    let last_row = max_lines.map_or(usize::MAX, |lines| lines.max(1) - 1);
    let mut row = 0;
    let mut row_start = 0;
    let mut row_width = px(0.);
    // The last place this row may end, and the row's width up to it.
    let mut candidate: Option<(usize, Pixels)> = None;
    for ix in 0..by_text.len() {
        let (index, width) = (by_text[ix].index, by_text[ix].width);
        if ix > row_start && breaks.binary_search(&index).is_ok() {
            candidate = Some((ix, row_width));
        }
        let hangs = text.as_bytes().get(index) == Some(&b' ');
        if row_width + width > wrap_width && !hangs && ix > row_start && row < last_row {
            let (start, before) = candidate.take().unwrap_or((ix, row_width));
            row += 1;
            row_start = start;
            row_width -= before;
            for cluster in &mut by_text[start..ix] {
                cluster.row = row;
            }
        }
        by_text[ix].row = row;
        row_width += width;
    }
    row + 1
}

impl WrappedLineLayout {
    /// The place of byte `index` in a line that [`LineLayout::rows_in_reading_order`] laid out. None for any other line.
    pub(super) fn reordered_position_for_index(&self, index: usize, line_height: Pixels) -> Option<Point<Pixels>> {
        self.unwrapped_layout.reordered_clusters()?;
        let mut row = 0;
        let mut row_x = px(0.);
        let mut found: Option<(usize, Point<Pixels>)> = None;
        for (run_ix, run) in self.unwrapped_layout.runs.iter().enumerate() {
            for (glyph_ix, glyph) in run.glyphs.iter().enumerate() {
                if self.wrap_boundaries.get(row) == Some(&WrapBoundary { run_ix, glyph_ix }) {
                    row += 1;
                    row_x = glyph.position.x;
                }
                if glyph.index <= index && found.is_none_or(|(best, _)| glyph.index > best) {
                    found = Some((glyph.index, point(glyph.position.x - row_x, line_height * row as f32)));
                }
            }
        }
        found.map(|(_, position)| position)
    }
}
