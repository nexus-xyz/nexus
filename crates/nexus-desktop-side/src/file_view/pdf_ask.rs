//! Ask the agent about a PDF selection, the reader's part: the selected passage with where it is from, handed to the
//! window, which drafts the message and opens the chat (`apps/desktop/src/workspace/side_chat/pdf_ask.rs`). The row in
//! the right-click menu and the key (⌥⌘A, `ASK_AGENT_KEYS`) send `AskPdfAgent`, which the window takes; it then asks
//! the Files tool for the passage (`Files::ask_pdf`). A selection over pages whose text has not come yet is `Waiting`:
//! the text is asked of the render thread, as a copy does, and the window asks again.
use super::*;
use gpui_kit::actions;

actions!(file_view, [AskPdfAgent]);

/// Ask the agent about the selection, on and off a Mac: ⌥⌘A / Ctrl+Alt+A, free of the window's ⇧⌘A (Artifacts).
pub const ASK_AGENT_KEYS: &str = if cfg!(target_os = "macos") {
    "alt-cmd-a"
} else {
    "ctrl-alt-a"
};

/// A selected passage and where it is from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdfPassage {
    /// The passage in reading order.
    pub text: String,
    /// What the book is called, as a citation names it (`pdf_citation::title`).
    pub book: String,
    /// Its pages, printed and in the file: "p. 56 (file 70)".
    pub pages: String,
    /// The PDF's path on this computer, absolute where the folder it opened from is known.
    pub path: String,
}

/// What the Files tool answers to a request to ask about the selection.
#[derive(Debug, PartialEq, Eq)]
pub enum PdfAsk {
    Passage(PdfPassage),
    /// The text of pages the selection needs is coming; ask again shortly.
    Waiting,
    /// No PDF page is shown or nothing is selected.
    Nothing,
}

impl PdfPages {
    /// The selected passage, or the pages it waits on, with `path` as the PDF's path.
    fn passage_to_ask(&mut self, path: String) -> PdfAsk {
        let found = if let Some(canvas) = self.canvas.as_mut().filter(|_| self.mode != ReadMode::OnePage) {
            match canvas.ask() {
                None => return PdfAsk::Nothing,
                Some(Err(())) => return PdfAsk::Waiting,
                Some(Ok(found)) => found,
            }
        } else if let Some(text) = self.selected_text() {
            (text, (self.page, self.page))
        } else {
            return PdfAsk::Nothing;
        };
        let (text, (first, last)) = found;
        PdfAsk::Passage(PdfPassage {
            text,
            book: super::super::pdf_citation::title(&self.info, &self.path),
            pages: super::super::pdf_citation::pages_in_file(
                (first, self.labels.printed(first)),
                (last, self.labels.printed(last)),
            ),
            path,
        })
    }
}

impl FileView {
    /// The selection of the PDF shown, for the window to ask the agent about.
    pub(crate) fn ask_selection(&mut self) -> PdfAsk {
        let path = self.pdf_full_path();
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return PdfAsk::Nothing;
        };
        pdf.passage_to_ask(path)
    }

    /// The PDF's path, made absolute with the session's folder when it opened relative to it.
    fn pdf_full_path(&self) -> String {
        match &self.place {
            Place::Here(Ok(folder)) if std::path::Path::new(&self.path).is_relative() => folder
                .path
                .join(self.path.strip_prefix("./").unwrap_or(&self.path))
                .to_string_lossy()
                .into_owned(),
            _ => self.path.clone(),
        }
    }

    /// The right-click menu's row: close the menu and send the action to the window.
    pub(super) fn ask_from_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_pdf_menu(cx);
        window.dispatch_action(Box::new(AskPdfAgent), cx);
    }
}

#[cfg(test)]
#[path = "pdf_ask_tests.rs"]
mod tests;
