//! Keep nearby page text and the pages in use by reader actions.

use super::super::pdf_marks::PdfNotes;
use super::{Canvas, Mark, TEXT_PAGES_KEPT, reader};

impl Canvas {
    /// Include the neighbours used to recognise running headers across pages.
    pub(in super::super) fn selection_pages(&self, a: Mark, b: Mark) -> std::ops::RangeInclusive<usize> {
        let around = if a.page == b.page { 0 } else { reader::AROUND };
        let first = a.page.min(b.page).saturating_sub(around);
        let last = (a.page.max(b.page) + around).min(self.sizes.len().saturating_sub(1));
        first..=last
    }

    pub(super) fn keep_text(&mut self, reveal: Option<usize>, quote: Option<usize>, notes: &PdfNotes) {
        let margin = TEXT_PAGES_KEPT / 2;
        let near = self.in_view.start.saturating_sub(margin)..self.in_view.end + margin;
        // The target may arrive before the preview timer fires.
        let source = self.hover.as_ref().map(|hover| hover.page);
        let target = self
            .hover
            .as_ref()
            .and_then(|hover| self.link_page(hover.page, hover.link));
        let editing = notes
            .editing()
            .and_then(|id| notes.passages.spans(id))
            .and_then(|spans| spans.first())
            .map(|span| span.page);
        let popover = notes.passages.popover_page();
        for page in [quote, editing, popover]
            .into_iter()
            .flatten()
            .filter(|page| *page < self.sizes.len())
        {
            self.engine.text(page);
        }
        let pinned = [source, target, reveal, quote, editing, popover];
        if self.asking != self.selection {
            self.asking = None;
        }
        let waiting = self
            .selection
            .filter(|selection| {
                self.copying.is_some_and(|(marks, _)| marks == *selection)
                    || self.asking == Some(*selection)
                    || notes.passages.waiting_for(*selection)
            })
            .map(|(a, b)| self.selection_pages(a, b));
        self.texts.retain(|&page, _| {
            if near.contains(&page)
                || pinned.contains(&Some(page))
                || self.selection.is_some_and(|(a, b)| a.page == page || b.page == page)
                || waiting.as_ref().is_some_and(|pages| pages.contains(&page))
            {
                return true;
            }
            self.engine.forget_text(page);
            false
        });
    }
}
