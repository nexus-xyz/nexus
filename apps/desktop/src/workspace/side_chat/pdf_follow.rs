//! Follow a checked citation: the window's part. An answer's `[p.N: "exact words"]` is checked against the PDF it is
//! about once the answer has finished (`crates/nexus-desktop-side/src/files/pdf_quotes.rs`): the PDF an Ask draft named
//! (`PDF: <path>`), else the one the Files tool shows. The views that draw the answer then draw its citations as
//! `nexus-pdf://` links (`ui::cited_answers`), never rewriting the stored text; a click opens the PDF at the quote.
//!
//! Free functions over the window, not another `impl Workspace` file (`apps/desktop/ARCHITECTURE.md`).
use super::*;
use crate::side::file_view::{QuoteLink, ask_path};
use crate::ui::cited_answers;
use std::sync::Arc;

/// Install what follows a quote link and what checks an answer in this window, for views that draw answers.
///
/// Both run deferred: they are called from views drawing inside the window's update (a session's answer, a chat
/// projection), where the window's `Workspace` may already be borrowed.
pub(in crate::workspace) fn install(window: &mut Window, cx: &mut Context<Workspace>) {
    let follow_to = cx.entity().downgrade();
    let check_in = follow_to.clone();
    cited_answers::install(
        window.window_handle().window_id(),
        Arc::new(move |href, window, cx| {
            let href = href.to_string();
            let follow_to = follow_to.clone();
            window.defer(cx, move |window, cx| {
                let _ = follow_to.update(cx, |workspace, cx| follow(workspace, &href, window, cx));
            });
        }),
        Arc::new(move |named, answer, window, cx| {
            let path = named
                .as_deref()
                .and_then(ask_path)
                .filter(|path| path.to_ascii_lowercase().ends_with(".pdf"));
            let check_in = check_in.clone();
            window.defer(cx, move |window, cx| {
                let _ = check_in.update(cx, |workspace, cx| check(workspace, path, answer, window, cx));
            });
        }),
        cx,
    );
}

/// A chat answer has finished: its citations are checked against the PDF the Files tool shows (a chat has no Ask draft).
pub(in crate::workspace) fn answer_finished(
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let last = workspace
        .open_chat
        .entries(cx)
        .last()
        .filter(|entry| entry.answer.is_some() && !entry.streaming)
        .map(|entry| entry.streamed.clone());
    if let Some(text) = last {
        cited_answers::want(None, &text, window, cx);
    }
}

/// The Files tool changed (a file opened, a tab came forward): an answer that found no PDF to check against is asked
/// again, now that there may be one.
pub(in crate::workspace) fn files_changed(window: &mut Window, cx: &mut Context<Workspace>) {
    if cited_answers::unchecked(cx) {
        // After this update: the check asks the window for the Files tool.
        cx.defer_in(window, |_, window, cx| cited_answers::retry(window, cx));
    }
}

/// A click on a quote link: show its quote. Only a PDF's path is followed.
fn follow(workspace: &mut Workspace, href: &str, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(link) = QuoteLink::parse(href).filter(|link| link.path.to_ascii_lowercase().ends_with(".pdf")) else {
        return;
    };
    workspace.follow_pdf_quote(&link, window, cx);
}

/// A finished answer with citations: check them, then draw them.
fn check(
    workspace: &mut Workspace,
    path: Option<String>,
    answer: String,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let text = answer.clone();
    let Some(checked) = workspace.side.cite_pdf_answer(path, answer, window, cx) else {
        // No PDF to check it against yet: it is asked again when one opens (`files_changed`).
        cited_answers::no_pdf(&text, cx);
        return;
    };
    cx.spawn_in(window, async move |this, cx| {
        if let Some((answer, rendered)) = checked.await {
            let _ = this.update(cx, |workspace, cx| shown(workspace, &answer, rendered, cx));
        }
    })
    .detach();
}

/// The check of `answer` is done: every view that draws it draws its links.
fn shown(workspace: &mut Workspace, answer: &str, rendered: String, cx: &mut Context<Workspace>) {
    cited_answers::set(answer, rendered, cx);
    workspace.show_cited_in_session(answer, cx);
    if let Some(chat) = workspace.open_side_chat() {
        chat.update(cx, |chat, cx| chat.show_cited(answer, cx));
    }
    workspace.open_chat.edit_entries(cx, |entries, cx| {
        for entry in entries.iter().filter(|entry| entry.streamed == answer) {
            if let Some(view) = &entry.answer {
                let drawn = cited_answers::show(answer, cx).to_string();
                view.update(cx, |state, cx| state.set_text(&drawn, cx));
            }
        }
    });
    cx.notify();
}
