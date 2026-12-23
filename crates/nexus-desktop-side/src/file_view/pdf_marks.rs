//! The PDF reader's notes on screen: the shared pieces each markup feature builds on (`pdf_notes.rs` keeps the notes,
//! `pdf_anchor.rs` finds passages again). An open PDF loads its notes off the UI thread once its bytes are read, by
//! their hash (`FileView::load_pdf_notes`), and saves them a moment after a change (`FileView::notes_changed`) and when
//! the document goes. The markup tool in hand (`MarkupTool`) is the PDF's; the toolbar shows the tools in one slot,
//! before Find (`markup_tools`). The canvas paints each page's notes from one hook (`paint_page`), in three layers:
//! paper, then highlights and underlines, then find's tints, then ink on the page, then the selection (a match or a
//! selection always shows), then cards over the page and its links. The view's own marks, over the pages but not on any
//! (flags at the view's edges, notes on the desk), come from another (`paint_view`). Each feature fills its own part;
//! nothing is drawn yet.
//!
//! Cards and a stroke being drawn are elements and paths. Finished ink on a page is one bitmap per page and zoom
//! bucket, drawn on the render thread: it counts in the reader's page budget and is freed with `free_image` when its
//! page leaves the drawn set, as page drawings are (and registers with the reader's memory cap where that lands).

use super::super::pdf_notes::{self, Notes};
use super::*;

/// The markup tool in hand: what a press on the page does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(dead_code, reason = "the markup features choose the tools")]
pub(super) enum MarkupTool {
    /// Select text and follow links, as without notes.
    #[default]
    None,
    /// Stick a card where the page is pressed.
    Note,
    /// Draw on the page, or on a card.
    Pen,
    /// Rub ink out.
    Eraser,
    /// Highlight the text selected.
    Highlight,
}

/// One open PDF's notes, and the markup tool in hand.
#[derive(Default)]
pub(super) struct PdfNotes {
    /// None while they load.
    pub(super) notes: Option<Notes>,
    #[allow(dead_code, reason = "the markup features read the tool")]
    pub(super) tool: MarkupTool,
    /// Highlights and passage notes: where each is found, and their popovers (`pdf_passages.rs`).
    pub(super) passages: super::pdf_passages::Passages,
    /// The revision last saved, or being saved: a change past it saves again.
    saved: Option<u64>,
    _load: Option<Task<()>>,
    _save: Option<Task<()>>,
}

impl FileView {
    /// Load the notes of the PDF just read, by the hash of its bytes, off the UI thread. Notes carried from the file's
    /// earlier bytes save under the new ones.
    pub(super) fn load_pdf_notes(&mut self, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let bytes = pdf.bytes.clone();
        let read = Arc::as_ptr(&bytes) as usize;
        let path = pdf.path.clone();
        let load = cx.background_executor().spawn(async move {
            let key = pdf_notes::key_of(&bytes);
            pdf_notes::load(&key, &path)
        });
        pdf.notes._load = Some(cx.spawn(async move |this, cx| {
            let notes = load.await;
            let _ = this.update(cx, |this, cx| {
                // Only the PDF it was read for: another may have opened since.
                let Some(pdf) = this.pdf_mut().filter(|pdf| Arc::as_ptr(&pdf.bytes) as usize == read) else {
                    return;
                };
                let carried = notes.carried;
                pdf.notes.saved = (!carried).then(|| notes.revision());
                pdf.notes.notes = Some(notes);
                if carried {
                    this.notes_changed(cx);
                }
                cx.notify();
            });
        }));
    }

    /// The notes changed (a feature added, moved, edited, recoloured or deleted one): paint again, and save them once
    /// they settle.
    pub(super) fn notes_changed(&mut self, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        pdf.notes._save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PDF_SETTLE).await;
            let Ok(Some((notes, path))) = this.update(cx, |this, _| this.notes_to_save()) else {
                return;
            };
            cx.background_executor()
                .spawn(async move { pdf_notes::save(&notes, &path) })
                .await;
        }));
        cx.notify();
    }

    /// Save the notes now if they changed since they were last saved: the document is going.
    pub(super) fn save_pdf_notes_now(&mut self, cx: &mut Context<Self>) {
        if let Some((notes, path)) = self.notes_to_save() {
            cx.background_executor()
                .spawn(async move { pdf_notes::save(&notes, &path) })
                .detach();
        }
    }

    /// The notes to save and the PDF's path, if they changed since they were last saved; marked saved.
    fn notes_to_save(&mut self) -> Option<(Notes, String)> {
        let pdf = self.pdf_mut()?;
        let notes = pdf.notes.notes.as_ref()?;
        if pdf.notes.saved == Some(notes.revision()) {
            return None;
        }
        pdf.notes.saved = Some(notes.revision());
        Some((notes.clone(), pdf.path.clone()))
    }
}

/// The markup tools, in the toolbar before Find (Note, Pen and Eraser in the mock), each choosing a `MarkupTool`.
pub(super) fn markup_tools(pdf: &PdfPages, palette: Palette, cx: &mut Context<FileView>) -> Vec<AnyElement> {
    let _ = (pdf, palette, cx);
    Vec::new()
}

/// A page shown on the canvas, to paint its notes on: the page (from 0), its top left on the canvas, and the scale in
/// logical pixels per point. Notes are in points from the page's top left (`pdf_notes::PagePoint`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PagePlace {
    pub(super) page: usize,
    pub(super) origin: [f32; 2],
    pub(super) scale: f32,
}

#[allow(dead_code, reason = "the markup features place notes with it")]
impl PagePlace {
    /// Where the page's point `[x, y]` is on the canvas.
    pub(super) fn at(self, [x, y]: [f32; 2]) -> [f32; 2] {
        [self.origin[0] + x * self.scale, self.origin[1] + y * self.scale]
    }

    /// Where the page's box `[left, top, right, bottom]` is on the canvas.
    pub(super) fn rect(self, [left, top, right, bottom]: [f32; 4]) -> [f32; 4] {
        let [left, top] = self.at([left, top]);
        let [right, bottom] = self.at([right, bottom]);
        [left, top, right, bottom]
    }
}

/// What a page paints of its notes: under find's tints, between them and the selection, and over the page and its
/// links.
#[derive(Default)]
pub(super) struct PageMarks {
    pub(super) under: Vec<AnyElement>,
    pub(super) ink: Vec<AnyElement>,
    pub(super) over: Vec<AnyElement>,
}

/// The canvas's hook for each page shown: its notes, at `place`.
pub(super) fn paint_page(pdf: &PdfPages, place: PagePlace, cx: &mut Context<FileView>) -> PageMarks {
    let mut marks = PageMarks::default();
    let Some(notes) = pdf.notes.notes.as_ref() else {
        return marks;
    };
    let _ = notes;

    // Highlights, and passage notes' underlines and line flags (`marks.under`), their flags and cards, and the
    // selection's strip (`marks.over`).
    super::pdf_passages::paint(pdf, place, &mut marks, cx);

    // Ink on the page: its bitmap, and the stroke being drawn (`marks.ink`).

    // Cards stuck on the page, and a lifted card's outline (`marks.over`).

    marks
}

/// The view's own marks, over the pages, in a view `view` big (logical pixels, the toolbar included): flags at its
/// edges for the notes behind and ahead, and the notes on the desk.
pub(super) fn paint_view(pdf: &PdfPages, view: (f32, f32), cx: &mut Context<FileView>) -> Vec<AnyElement> {
    let mut marks = Vec::new();
    let Some(notes) = pdf.notes.notes.as_ref() else {
        return marks;
    };
    let _ = (notes, view);

    // A highlight's popover: recolour, delete.
    marks.extend(super::pdf_passages::popover(pdf, cx));

    // Flags: notes behind on the left edge, ahead on the right, at their height on their page.

    // Notes on the desk: loose ones, and lifted ones with Put back.

    marks
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn a_page_place_turns_page_points_into_canvas_pixels() {
        let place = PagePlace {
            page: 3,
            origin: [8., 1000.],
            scale: 1.5,
        };
        assert_eq!(place.at([10., 20.]), [23., 1030.]);
        assert_eq!(place.rect([0., 0., 100., 50.]), [8., 1000., 158., 1075.]);
        assert_eq!(MarkupTool::default(), MarkupTool::None);
    }
}
