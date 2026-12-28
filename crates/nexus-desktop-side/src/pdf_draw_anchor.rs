//! Recover passages saved before page indexes followed reading order.

use std::sync::Arc;

use hayro::hayro_interpret::TransformExt;
use hayro::hayro_syntax::Pdf;

use super::PageIndex;
use crate::pdf_anchor::{DocText, Found, Located, TextAnchor, locate};

/// Open the PDF only on the first miss. Each lookup drops its temporary page index.
pub(crate) fn draw_pages(bytes: Arc<Vec<u8>>) -> impl FnMut(usize) -> Option<PageIndex> {
    let mut pdf = None;
    move |page| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let pdf = pdf.get_or_insert_with(|| Pdf::new(bytes.clone()).ok()).as_ref()?;
            let sheet = pdf.pages().get(page)?;
            let (_, glyphs) = crate::pdf::text_of(sheet, sheet.initial_transform(true).to_kurbo());
            Some(PageIndex::build(&glyphs, None))
        }))
        .ok()
        .flatten()
    }
}

/// Prefer an exact match in either order to an approximate match. Return reading-order bytes
/// for both callers, plus the replacement selector for the next notes write.
pub(crate) fn locate_saved(
    anchor: &TextAnchor,
    doc: &DocText,
    indexes: &[Option<Arc<PageIndex>>],
    draw: &mut impl FnMut(usize) -> Option<PageIndex>,
) -> Option<(Located, Option<TextAnchor>)> {
    let current = locate(anchor, doc);
    if let Some(hit) = current
        && !matches!(hit.found, Found::Near { .. })
    {
        return Some((hit, None));
    }
    let page = anchor.position.page;
    let n = page.checked_sub(1)?;
    let recovered = indexes.get(n).and_then(Option::as_deref).and_then(|index| {
        let old = draw(n)?;
        if !old.folded().contains(&anchor.quote.exact) {
            return None;
        }
        let mut local = anchor.clone();
        local.position.page = 1;
        let old_doc = DocText::new([Some(old.folded())]);
        let hit = locate(&local, &old_doc)?;
        let (first, last) = old.glyphs_in(hit.start.1..hit.end.1)?;
        let range = index.folded_range(first, last);
        let start = (page, range.start);
        let end = (page, range.end);
        let replacement = doc.anchor(start, end)?;
        Some((
            Located {
                start,
                end,
                found: hit.found,
            },
            Some(replacement),
        ))
    });
    recovered.or_else(|| current.map(|hit| (hit, None)))
}
