//! The PDF reader's notes on screen: the shared pieces each markup feature builds on (`pdf_notes.rs` keeps the notes,
//! `pdf_anchor.rs` finds passages again). An open PDF loads its notes off the UI thread once its bytes are read, by
//! their hash (`FileView::load_pdf_notes`), and saves them a moment after a change (`FileView::notes_changed`) and when
//! the document goes. The markup tool in hand (`MarkupTool`) is the PDF's; the toolbar shows the tools in one slot,
//! before Find (`markup_tools`). Each page shown paints its notes from one hook (`paint_page`), on the canvas and one
//! page at a time alike (`paint_sheets`), in three layers:
//! paper, then highlights and underlines, then find's tints, then ink on the page, then the selection (a match or a
//! selection always shows), then cards over the page and its links. The view's own marks, over the pages but not on any
//! (flags at the view's edges, notes on the desk), come from another (`paint_view`). Each feature fills its own part
//! (ink: `pdf_ink.rs`).
//!
//! Cards and a stroke being drawn are elements and paths. Finished ink on a page is one bitmap per page and zoom
//! bucket, drawn on the render thread: the reader's memory cap counts it (`pdf_memory.rs`, `Holder::NoteInk`) through
//! `PdfNotes::held_ink` and lets it go through `PdfNotes::let_go_ink`; what is let go, or left when the document goes,
//! is freed with `free_image`, as page drawings are.
//!
//! Pages: `PagePlace::page` is the page's index from 0, as the canvas and the engine count; notes name file pages from
//! 1 (`pdf_notes::PagePoint::page`). Match them with `PagePlace::file_page`.

use super::super::pdf_notes::{self, Notes};
use super::pdf_memory::Held;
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
    /// The note selected (a card, or a highlight): Enter edits it, ⌫ deletes it, the colour keys recolour it.
    pub(super) selected: Option<pdf_notes::NoteId>,
    /// The card being typed in, dragged or showing its menu (`pdf_cards.rs`).
    pub(super) cards: super::pdf_cards::Cards,
    /// Ink: the stroke being drawn, and each page's ink bitmaps (`pdf_ink.rs`).
    pub(super) ink: super::pdf_ink::PdfInk,
    /// What ⌘Z takes back: strokes, erases and deleted notes (`pdf_undo.rs`).
    pub(super) undo: super::pdf_undo::History,
    /// Highlights and passage notes: where each is found, and their popover (`pdf_passages.rs`).
    pub(super) passages: super::pdf_passages::Passages,
    /// The card the pointer rests on and ⌥ held, which peek (`pdf_peek.rs`).
    pub(super) peek: super::pdf_peek::Peek,
    /// The desk lifted notes park on (`pdf_lift.rs`).
    pub(super) lift: super::pdf_lift::Lift,
    /// What other apps marked on the PDF, on offer to bring in (`pdf_bring_in.rs`).
    pub(super) offer: super::pdf_bring_in::Offer,
    /// The revision last saved, or being saved: a change past it saves again.
    saved: Option<u64>,
    _load: Option<Task<()>>,
    _save: Option<Task<()>>,
}

impl PdfNotes {
    /// The page ink bitmaps held, for the memory cap: one `Held` each, `Holder::NoteInk`, slot `Slot::NoteInk(key)`,
    /// ranked as the canvas ranks its drawings (`Rank::Visible` on a page in view, never let go). The ink keeps them
    /// (`pdf_ink.rs`), and frees them all with `free_image` when the document goes (`FileView::free_pdf_drawings`).
    pub(super) fn held_ink(&self) -> Vec<Held> {
        self.ink.held()
    }

    /// Let go of the page ink bitmap at `key` for the cap, to be freed with `free_image`.
    pub(super) fn let_go_ink(&mut self, key: super::pdf_ink::InkKey) -> Option<Arc<RenderImage>> {
        self.ink.let_go(key)
    }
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
            pdf_notes::load_with_id(&key, pdf_notes::id_of(&bytes).as_deref(), &path)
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
                this.look_for_other_marks(cx);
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
    let mut tools = vec![super::pdf_cards::note_button(pdf, palette, cx).into_any_element()];
    tools.extend(super::pdf_ink::ink_tools(pdf, palette, cx));
    tools
}

/// A page shown, to paint its notes on: `page`, its index FROM 0 (as the canvas and the engine count pages), its top
/// left where it is painted, and the scale in logical pixels per point. Notes are in points from the page's top left,
/// on file pages counted FROM 1 (`pdf_notes::PagePoint::page`): match notes to it with `file_page()`, never `page`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PagePlace {
    pub(super) page: usize,
    pub(super) origin: [f32; 2],
    pub(super) scale: f32,
}

#[allow(dead_code, reason = "the markup features place notes with it")]
impl PagePlace {
    /// The page as notes count it: the file page, from 1 (`PagePoint::page`, `Note::page`, `Notes::on_page`).
    pub(super) fn file_page(self) -> usize {
        self.page + 1
    }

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

/// The hook for each page shown, on the canvas (Continuous, Book) and one page at a time (`paint_sheets`): its notes,
/// at `place`. The notes on it: `notes.on_page(place.file_page())`.
pub(super) fn paint_page(pdf: &PdfPages, place: PagePlace, cx: &mut Context<FileView>) -> PageMarks {
    let mut marks = PageMarks::default();
    // A followed citation's flash: transient, so not behind the notes loading (`pdf_flash.rs`).
    super::pdf_flash::paint(pdf, place, &mut marks);
    let Some(notes) = pdf.notes.notes.as_ref() else {
        return marks;
    };
    // Ink on the page: its bitmap, and the stroke being drawn (`marks.ink`).
    let ink = super::pdf_ink::paint_page(pdf, notes, place, cx);
    marks.ink.extend(ink.ink);

    // With the Pen or the Eraser in hand, the surface that takes the pointer for them, over the page and its links but
    // under the cards (a card typed in takes the pen itself, `pdf_ink::card_surface`).
    marks.over.extend(ink.over);

    // Cards stuck on the page, and a lifted card's outline (`marks.over`).
    marks.over.extend(super::pdf_cards::spot_cards(pdf, notes, place, cx));

    // Highlights, and passage notes' underlines (`marks.under`); their line flags and cards, a passage's popover, and
    // the selection's strip (`marks.over`).
    super::pdf_passages::paint(pdf, place, &mut marks, cx);

    marks
}

/// One page at a time's hook: each page drawn (one, or a spread) paints its notes at the scale it was drawn, in the
/// same layers as on the canvas.
pub(super) fn paint_sheets(pdf: &PdfPages, cx: &mut Context<FileView>) -> PageMarks {
    let mut all = PageMarks::default();
    for sheet in pdf.drawn.iter().flat_map(|(sheets, _)| sheets) {
        let place = PagePlace {
            page: sheet.page.saturating_sub(1),
            origin: [sheet.left, 0.],
            scale: sheet.scale,
        };
        let marks = paint_page(pdf, place, cx);
        all.under.extend(marks.under);
        all.ink.extend(marks.ink);
        all.over.extend(marks.over);
    }
    all
}

/// The view's own marks, over the pages, in a view `view` big (logical pixels, the toolbar included): flags at its
/// edges for the notes behind and ahead, and the notes on the desk.
pub(super) fn paint_view(pdf: &PdfPages, view: (f32, f32), cx: &mut Context<FileView>) -> Vec<AnyElement> {
    let mut marks = Vec::new();
    let Some(notes) = pdf.notes.notes.as_ref() else {
        return marks;
    };
    let _ = notes;

    // Notes on the desk: loose ones (`pdf_desk.rs`, with the Note tool's catcher under them), and lifted ones with Put
    // back (`pdf_lift.rs`).
    marks.extend(super::pdf_desk::ground(pdf, view, cx));
    marks.push(super::pdf_lift::desk(pdf, view, cx));

    // Flags: notes behind on the left edge, ahead on the right, at their height on their page (`pdf_flags.rs`). Over
    // the desk, so a flag's preview (a popover, drawn last) is never under a desk card beside the pages.
    marks.extend(super::pdf_flags::flags(pdf, view, cx));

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
        assert_eq!(place.file_page(), 4, "notes count file pages from 1");
        assert_eq!(MarkupTool::default(), MarkupTool::None);
    }
}
