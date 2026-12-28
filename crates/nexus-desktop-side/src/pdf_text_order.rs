//! Search reads blocks in page order. Drawing still uses the original glyph indices.

use crate::pdf::PageGlyph;
use crate::pdf_blocks::Blocks;

/// Both maps stay empty when reading order matches draw order.
#[derive(Debug, Default)]
pub(super) struct ReadingOrder {
    order: Vec<u32>,
    rank: Vec<u32>,
}

impl ReadingOrder {
    pub(super) fn of(count: usize, blocks: &Blocks) -> Self {
        if blocks.blocks().last().map(|b| b.end as usize) != Some(count)
            || (0..count).all(|i| blocks.rank(i) == Some(i))
        {
            return Self::default();
        }
        let mut order = Vec::with_capacity(count);
        let mut rank = vec![0; count];
        for block in 0..blocks.blocks().len() {
            for glyph in blocks.glyphs_of(block) {
                rank[glyph] = order.len() as u32;
                order.push(glyph as u32);
            }
        }
        Self { order, rank }
    }

    /// The glyph at each reading position; empty when reading order is draw order.
    pub(super) fn order(&self) -> &[u32] {
        &self.order
    }

    /// The order `order` gives (as `order()` returns it), or None when it is not a permutation of its glyphs.
    pub(super) fn from_order(order: Vec<u32>) -> Option<Self> {
        let mut rank = vec![u32::MAX; order.len()];
        for (position, &glyph) in order.iter().enumerate() {
            let slot = rank.get_mut(glyph as usize)?;
            if *slot != u32::MAX {
                return None;
            }
            *slot = position as u32;
        }
        Some(Self { order, rank })
    }

    pub(super) fn glyph(&self, position: usize) -> usize {
        self.order.get(position).map_or(position, |&g| g as usize)
    }

    pub(super) fn position(&self, glyph: usize) -> usize {
        self.rank.get(glyph).map_or(glyph, |&p| p as usize)
    }

    pub(super) fn glyphs(&self, count: usize) -> impl Iterator<Item = usize> + '_ {
        (0..count).map(|p| self.glyph(p))
    }

    pub(super) fn bytes(&self) -> usize {
        (self.order.capacity() + self.rank.capacity()) * size_of::<u32>()
    }
}

/// Tint the runs between two reading-order ends, skipping unrelated glyphs drawn between them.
pub(crate) fn span_boxes(glyphs: &[PageGlyph], blocks: Option<&Blocks>, first: usize, last: usize) -> Vec<[f32; 4]> {
    let Some(end) = glyphs.len().checked_sub(1) else {
        return vec![];
    };
    let (first, last) = (first.min(end), last.min(end));
    match blocks.filter(|b| !b.is_empty()) {
        Some(b) => crate::pdf_blocks::boxes(glyphs, b.runs(Some(first), Some(last), glyphs.len())),
        None => crate::reader::line_boxes(glyphs, first, last),
    }
}
