//! Export's "Save a copy with notes…": a copy of the PDF with every note in it as a standard annotation, beside the
//! original or wherever the save panel is told, never over the original (`pdf_export.rs`). Everything that takes time
//! (finding each passage on its page, writing, checking, the disk) runs off the UI thread; the result is one line in
//! the view's notice.

use std::collections::HashMap;

use super::super::pdf_anchor::DocText;
use super::super::pdf_engine::{Done, Engine};
use super::super::pdf_export::{self, CopyError, Saved};
use super::super::pdf_notes::{Kind, Note, NoteId, to_annotations};
use super::*;

#[cfg(test)]
#[path = "pdf_save_copy_tests.rs"]
mod tests;

/// What goes after the PDF's name in the copy's.
const COPY_SUFFIX: &str = " (with notes)";

/// Where each passage is found now, as the line boxes of its words with their pages (from 1): read with an engine of
/// its own over the bytes opened, so it neither waits for the view's find index nor disturbs it. A passage that is not
/// found is left out, and its note keeps only its card.
fn passage_lines(bytes: &Arc<Vec<u8>>, notes: &[Note]) -> Result<HashMap<NoteId, Vec<(usize, [f32; 4])>>, CopyError> {
    if !notes.iter().any(|note| matches!(note.kind, Kind::Passage(_))) {
        return Ok(HashMap::new());
    }
    let (mut engine, opened, mut answered) = Engine::open(bytes.clone()).map_err(|_| CopyError::Unreadable)?;
    let pages = opened.sizes.len();
    let mut wait = || futures::executor::block_on(futures::StreamExt::next(&mut answered));
    engine.index(0);
    let mut indexes = vec![None; pages];
    for _ in 0..pages {
        loop {
            match wait() {
                Some(Done::Indexed(page, index)) => {
                    indexes[page] = Some(index);
                    break;
                }
                Some(_) => {}
                None => return Err(CopyError::Unreadable),
            }
        }
    }
    let doc = DocText::new(indexes.iter().map(|index| index.as_deref().map(|index| index.folded())));
    let mut draw = crate::pdf_find::draw_pages(bytes.clone());
    let mut found = Vec::new();
    for note in notes {
        let Kind::Passage(passage) = &note.kind else {
            continue;
        };
        if let Some((located, _)) = crate::pdf_find::locate_saved(&passage.anchor, &doc, &indexes, &mut draw) {
            found.push((note.id.clone(), doc.pages_of(&located)));
        }
    }
    let mut needed: Vec<usize> = found
        .iter()
        .flat_map(|(_, spans)| spans.iter().map(|(page, _)| page - 1))
        .collect();
    needed.sort_unstable();
    needed.dedup();
    for page in &needed {
        engine.text(*page);
    }
    let mut texts = HashMap::new();
    while texts.len() < needed.len() {
        match wait() {
            Some(Done::Text(page, text)) => {
                texts.insert(page, text);
            }
            Some(_) => {}
            None => return Err(CopyError::Unreadable),
        }
    }
    let mut lines = HashMap::new();
    for (id, spans) in found {
        let mut boxes = Vec::new();
        for (page, range) in spans {
            let (Some(Some(index)), Some(text)) = (indexes.get(page - 1), texts.get(&(page - 1))) else {
                continue;
            };
            if let Some((first, last)) = index.glyphs_in(range) {
                boxes.extend(
                    crate::pdf_find::span_boxes(&text.glyphs, Some(&text.blocks), first, last)
                        .into_iter()
                        .map(|line| (page, line)),
                );
            }
        }
        if !boxes.is_empty() {
            lines.insert(id, boxes);
        }
    }
    Ok(lines)
}

/// Make the copy: find the passages, turn the notes into annotations, write and check the copy at `copy`.
fn make_copy(bytes: Arc<Vec<u8>>, notes: Vec<Note>, source: PathBuf, copy: PathBuf) -> Result<Saved, CopyError> {
    let lines = passage_lines(&bytes, &notes)?;
    let annotations = to_annotations(&notes, |note| lines.get(&note.id).cloned());
    pdf_export::save_copy(&bytes, &source, &copy, &annotations)
}

/// The words after a copy was saved.
fn saved_words(copy: &std::path::Path, notes: usize) -> String {
    let name = copy.file_name().map(|name| name.to_string_lossy().into_owned());
    format!(
        "Saved a copy with {notes} {} as {}.",
        if notes == 1 { "note" } else { "notes" },
        name.as_deref().unwrap_or("the copy")
    )
}

impl FileView {
    /// Ask where to save the copy (beside the PDF, named `<name> (with notes).pdf`), then write it off the UI thread
    /// and say how it went.
    pub(super) fn save_pdf_copy_with_notes(&mut self, cx: &mut Context<Self>) {
        let (bytes, notes, source, folder, name) = match &self.state {
            State::Ready {
                body: Body::Pdf(pdf), ..
            } => {
                let Some(notes) = pdf.notes.notes.as_ref().filter(|notes| !notes.is_empty()) else {
                    return;
                };
                let source = PathBuf::from(&pdf.path);
                let folder = source
                    .parent()
                    .filter(|folder| folder.has_root())
                    .map(std::path::Path::to_path_buf)
                    .or_else(dirs::home_dir)
                    .unwrap_or_default();
                let stem = source
                    .file_stem()
                    .map_or_else(|| "document".to_owned(), |stem| stem.to_string_lossy().into_owned());
                let name = format!("{stem}{COPY_SUFFIX}.pdf").replace(['/', '\\', ':'], "-");
                (pdf.bytes.clone(), notes.all().to_vec(), source, folder, name)
            }
            _ => return,
        };
        let chosen = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(copy))) = chosen.await else {
                return;
            };
            let count = notes.len();
            let _ = this.update(cx, |this, cx| {
                this.notice = Some("Saving a copy with notes…".into());
                cx.notify();
            });
            let made = cx
                .background_executor()
                .spawn(async move { make_copy(bytes, notes, source, copy) })
                .await;
            let words = match made {
                Ok(saved) => saved_words(&saved.path, count),
                Err(error) => {
                    log::warn!("a copy of the PDF with notes was not saved: {error:?}");
                    error.to_string()
                }
            };
            let _ = this.update(cx, |this, cx| {
                this.notice = Some(words.into());
                cx.notify();
            });
        })
        .detach();
    }
}
