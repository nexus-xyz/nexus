//! The bridge from an answer in the workspace to the PDF view of a path: check an answer's page citations against that
//! PDF (opening it if it is not open, and waiting for its find index), and follow a link to a quote in it
//! (`file_view/pdf_quotes.rs`).

use super::Files;
use crate::file_view::{Cited, FileView, MOST_WAIT, POLL, QuoteLink};
use gpui_kit::{App, Context, Entity, Task, Window};

impl Files {
    /// The open view of the file at `path`, as the tree or an answer names it.
    fn view_of(&self, path: &str, cx: &App) -> Option<Entity<FileView>> {
        self.tabs.views().into_iter().find(|view| {
            let view = view.read(cx);
            view.path() == path || view.resolved_path() == Some(path)
        })
    }

    /// The path of the PDF on show, the one an answer is about when its chat names none.
    pub fn open_pdf_path(&self, cx: &App) -> Option<String> {
        let view = self.tabs.current()?.read(cx);
        view.shows_pdf().then(|| view.path().to_string())
    }

    /// Whether `path` is open here as a view (a PDF's link opens it again when it is not).
    pub fn has_view(&self, path: &str, cx: &App) -> bool {
        self.view_of(path, cx).is_some()
    }

    /// `answer`'s page citations checked against the PDF at `path`, drawn with links (`file_view::pdf_quotes`): the PDF
    /// opens first when it is not open, and the check waits for every page to be indexed. None when the answer has no
    /// citation, `path` is no PDF, or the PDF never indexes (`MOST_WAIT`). The answer is not changed.
    pub fn cite_answer(
        &mut self,
        path: String,
        answer: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Option<String>> {
        let view = match self.view_of(&path, cx) {
            Some(view) => view,
            None => {
                self.open_at(path.clone(), None, window, cx);
                match self.view_of(&path, cx) {
                    Some(view) => view,
                    None => return Task::ready(None),
                }
            }
        };
        // Weak, so a tab closed while its index builds is let go, not kept indexing.
        let view = view.downgrade();
        cx.spawn(async move |_, cx| {
            let mut waited = std::time::Duration::ZERO;
            while waited < MOST_WAIT {
                match view.update(cx, |view, cx| view.cited(&path, &answer, cx)).ok()? {
                    Cited::Ready(rendered) => return rendered,
                    Cited::Later => {
                        cx.background_executor().timer(POLL).await;
                        waited += POLL;
                    }
                    Cited::Never => return None,
                }
            }
            None
        })
    }

    /// Open the PDF `link` names (unless it is open) and show its quote: the history-aware jump to the page, then its
    /// words selected.
    pub fn follow_quote(&mut self, link: &QuoteLink, window: &mut Window, cx: &mut Context<Self>) {
        let view = match self.view_of(&link.path, cx) {
            Some(view) => view,
            None => {
                self.open_at(link.path.clone(), None, window, cx);
                match self.view_of(&link.path, cx) {
                    Some(view) => view,
                    None => return,
                }
            }
        };
        view.update(cx, |view, cx| {
            let quote = link.quote.as_deref().unwrap_or_default();
            if link.check {
                view.goto_check(link.page, quote, cx)
            } else {
                view.goto_quote(link.page, quote, cx)
            }
        });
        cx.notify();
    }
}
