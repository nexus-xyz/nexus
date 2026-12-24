//! The offer to bring in what other apps marked on a PDF (`pdf_import.rs`): once the notes are loaded, the PDF is read for
//! marks made elsewhere off the UI thread, and when there are some the view shows one line, "This PDF has N highlights
//! and notes from other apps. Bring them in?", with Bring in and Not now. Bring in finds the words under the highlights
//! off the UI thread, adds the notes together and pushes one entry on the shared history, so ⌘Z takes them all back
//! (`pdf_undo.rs`). Not now is kept for this file (by its bytes' hash) and the offer does not come back. The PDF itself
//! is never written.

use super::super::pdf_import::{self, Brought, Memory};
use super::super::pdf_notes::{Annotation, NoteId, NotesKey};
use super::pdf_marks::PdfNotes;
use super::pdf_undo::Change;
use super::*;

#[cfg(test)]
#[path = "pdf_bring_in_tests.rs"]
mod tests;

/// One open PDF's offer.
#[derive(Default)]
pub(super) struct Offer {
    /// The marks on offer: another app's, not already notes and not brought in before. Empty once taken or put off.
    pub(super) marks: Vec<Annotation>,
    /// How many other marks stay as they are.
    other: usize,
    memory: Memory,
    key: Option<NotesKey>,
    working: bool,
    _scan: Option<Task<()>>,
    _work: Option<Task<()>>,
}

impl Offer {
    /// The line to show, with its marks counted; None when there is nothing to offer or it is being brought in.
    pub(super) fn words(&self) -> Option<String> {
        (!self.working && !self.marks.is_empty()).then(|| pdf_import::offer_words(self.marks.len()))
    }

    /// Put the offer off for good, for this file: the marks go and "Not now" is remembered. What to keep on disk.
    fn put_off(&mut self) -> Option<(NotesKey, Memory)> {
        self.marks.clear();
        self.memory.not_now = true;
        Some((self.key.clone()?, self.memory.clone()))
    }
}

/// The words after the marks were brought in.
fn brought_words(count: usize, left_out: usize, other: usize) -> String {
    let mut words = format!(
        "Brought in {count} {} from other apps. ⌘Z takes them back.",
        if count == 1 { "mark" } else { "marks" }
    );
    let left = left_out + other;
    if left > 0 {
        words.push_str(&format!(
            " {left} {} left as {} {}.",
            if left == 1 { "mark was" } else { "marks were" },
            if left == 1 { "it" } else { "they" },
            if left == 1 { "is" } else { "are" },
        ));
    }
    words
}

impl PdfNotes {
    /// Take back an import (⌘Z): the notes it added go, with what the view holds of them. What to keep on disk, so the
    /// marks are offered again.
    pub(super) fn take_back_import(&mut self, ids: &[NoteId]) -> Option<(NotesKey, Memory)> {
        for id in ids {
            if let Some(notes) = self.notes.as_mut() {
                notes.delete(id);
            }
            self.forget_card(id);
            if self.selected.as_ref() == Some(id) {
                self.selected = None;
            }
            self.passages.forget(id);
            self.peek.forget(id);
            self.offer.memory.imported.remove(&id.0);
        }
        Some((self.offer.key.clone()?, self.offer.memory.clone()))
    }

    /// The marks of `scan` that are new to this PDF: not notes already, and not brought in before.
    fn offer_marks(&mut self, marks: Vec<Annotation>, other: usize, memory: Memory, key: NotesKey) {
        let kept = |mark: &Annotation| {
            let id = NoteId(mark.name.clone());
            self.notes.as_ref().is_some_and(|notes| notes.get(&id).is_some()) || memory.imported.contains(&mark.name)
        };
        let marks = marks.into_iter().filter(|mark| !kept(mark)).collect();
        self.offer.marks = marks;
        self.offer.other = other;
        self.offer.memory = memory;
        self.offer.key = Some(key);
    }

    /// The notes `brought` holds, added; the ones that were not (`Full`) are left. The ids added, one entry for ⌘Z, and
    /// what to keep on disk.
    fn add_brought(&mut self, brought: Brought, marks: &[Annotation]) -> (Vec<NoteId>, Option<(NotesKey, Memory)>) {
        let mut added = Vec::new();
        if let Some(notes) = self.notes.as_mut() {
            for note in brought.notes {
                let id = note.id.clone();
                if notes.get(&id).is_some() {
                    continue;
                }
                if notes.add(note).is_err() {
                    log::warn!("the PDF's notes are full: the rest of what other apps marked was left out");
                    break;
                }
                added.push(id);
            }
        }
        if !added.is_empty() {
            self.undo.push(Change::Imported(added.clone()));
        }
        // Brought in or not, they are not offered again.
        self.offer
            .memory
            .imported
            .extend(marks.iter().map(|mark| mark.name.clone()));
        self.offer.marks.clear();
        self.offer.working = false;
        let kept = self.offer.key.clone().map(|key| (key, self.offer.memory.clone()));
        (added, kept)
    }
}

fn keep(kept: Option<(NotesKey, Memory)>, cx: &mut Context<FileView>) {
    if let Some((key, memory)) = kept {
        cx.background_executor()
            .spawn(async move { pdf_import::remember(&key, &memory) })
            .detach();
    }
}

impl FileView {
    /// Once the notes are loaded: read the PDF for other apps' marks off the UI thread, and offer them.
    pub(super) fn look_for_other_marks(&mut self, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let Some(key) = pdf.notes.notes.as_ref().map(|notes| notes.key.clone()) else {
            return;
        };
        let bytes = pdf.bytes.clone();
        let read = Arc::as_ptr(&bytes) as usize;
        let looking = key.clone();
        let look = cx.background_executor().spawn(async move {
            let memory = pdf_import::recall(&looking);
            let scan = if memory.not_now {
                None
            } else {
                pdf_import::scan(&bytes).ok()
            };
            (memory, scan)
        });
        pdf.notes.offer._scan = Some(cx.spawn(async move |this, cx| {
            let (memory, scan) = look.await;
            let _ = this.update(cx, |this, cx| {
                let Some(pdf) = this.pdf_mut().filter(|pdf| Arc::as_ptr(&pdf.bytes) as usize == read) else {
                    return;
                };
                let scan = scan.unwrap_or_default();
                pdf.notes.offer_marks(scan.marks, scan.other, memory, key);
                cx.notify();
            });
        }));
    }

    /// Bring in: find the words under the highlights off the UI thread, then add every note at once.
    pub(super) fn bring_in_marks(&mut self, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let offer = &mut pdf.notes.offer;
        if offer.working || offer.marks.is_empty() {
            return;
        }
        offer.working = true;
        let marks = offer.marks.clone();
        let bytes = pdf.bytes.clone();
        let read = Arc::as_ptr(&bytes) as usize;
        let work = cx
            .background_executor()
            .spawn(async move { pdf_import::bring_in(&bytes, &marks).map(|brought| (brought, marks)) });
        pdf.notes.offer._work = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| this.brought_in(read, result, cx));
        }));
        self.notice = Some("Bringing them in…".into());
        cx.notify();
    }

    fn brought_in(&mut self, read: usize, result: Result<(Brought, Vec<Annotation>), String>, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut().filter(|pdf| Arc::as_ptr(&pdf.bytes) as usize == read) else {
            return;
        };
        let words = match result {
            Ok((brought, marks)) => {
                let (left_out, other) = (brought.left_out, pdf.notes.offer.other);
                let (added, kept) = pdf.notes.add_brought(brought, &marks);
                keep(kept, cx);
                if !added.is_empty() {
                    self.notes_changed(cx);
                }
                brought_words(added.len(), left_out, other)
            }
            Err(error) => {
                log::warn!("the marks other apps made could not be brought in: {error}");
                pdf.notes.offer.working = false;
                "The marks from other apps could not be read, so none were brought in.".to_owned()
            }
        };
        self.notice = Some(words.into());
        cx.notify();
    }

    /// Not now: the offer goes, and does not come back for this file.
    pub(super) fn put_off_marks(&mut self, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let kept = pdf.notes.offer.put_off();
        keep(kept, cx);
        cx.notify();
    }

    /// ⌘Z took an import back: the marks are offered again, so keep that.
    pub(super) fn kept_after_undo(&mut self, kept: Option<(NotesKey, Memory)>, cx: &mut Context<Self>) {
        keep(kept, cx);
    }

    /// The one line over the PDF, with its two buttons, when other apps' marks are on offer.
    pub(super) fn bring_in_strip(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &self.state
        else {
            return None;
        };
        let words = pdf.notes.offer.words()?;
        Some(
            h_flex()
                .flex_none()
                .px(px(INSET))
                .pb(px(6.))
                .gap(px(8.))
                .items_center()
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(palette.faint)
                .child(div().child(words))
                .child(
                    h_flex()
                        .gap(px(4.))
                        .child(
                            link_button("pdf-bring-in", "Bring in", false, palette)
                                .debug_selector(|| "pdf-bring-in".into())
                                .on_click(cx.listener(|this, _, _, cx| this.bring_in_marks(cx))),
                        )
                        .child(
                            link_button("pdf-not-now", "Not now", false, palette)
                                .debug_selector(|| "pdf-not-now".into())
                                .on_click(cx.listener(|this, _, _, cx| this.put_off_marks(cx))),
                        ),
                )
                .into_any_element(),
        )
    }
}
