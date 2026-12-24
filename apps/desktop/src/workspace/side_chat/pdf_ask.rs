//! Ask the agent about a selected passage of a PDF: the window's part. The reader sends `AskPdfAgent` (its right-click
//! menu's row, or ⌥⌘A on the page); this asks the Files tool for the passage (`file_view/pdf_ask.rs`), drafts the first
//! message, unsent, and opens a side chat beside the open session with it waiting in the chat's composer.
//!
//! A side chat hangs off a session (`wb_side_chat` takes its parent's id), so with no session open there is none to
//! open: Ask opens the new-session composer with the draft in it instead, where the person picks the project and sends.
use super::*;
use crate::side::file_view::{AskPdfAgent, PdfAsk, PdfPassage};
use nexus_workbench::cite;
use std::time::Duration;

/// What the agent is told about citing, ending the draft. The page is the printed one, which the checker and the
/// reader's jumps both use (`[p.56: "..."]`), not the file's.
const CITATION_RULE: &str =
    "Cite the book as [p.N: \"exact words\"] with N the printed page; mark your own claims as yours.";

/// How long to wait between asks while the text of pages the selection spans comes, and how many times to ask.
const TEXT_WAIT: Duration = Duration::from_millis(50);
const TEXT_TRIES: usize = 100;

/// The first message: the passage as a quote block, where it is from (the book, its printed page and file page), the
/// PDF's path for the agent to read it by, and the citation rule; ending where the question goes. None for a passage
/// of nothing but space.
pub(super) fn draft(passage: &PdfPassage) -> Option<String> {
    let quote = cite::quote_block(&passage.text);
    if quote.is_empty() {
        return None;
    }
    Some(format!(
        "{quote}\n\nFrom {}, {}.\nPDF: {}\n\n{CITATION_RULE}\n\n",
        passage.book, passage.pages, passage.path
    ))
}

/// ⌥⌘A or the PDF menu's Ask agent: the selection of the PDF shown goes to the agent. Free functions over the window,
/// not another `impl Workspace` file (`apps/desktop/ARCHITECTURE.md`).
pub(in crate::workspace) fn on_ask_pdf_agent(
    workspace: &mut Workspace,
    _: &AskPdfAgent,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    ask_about_pdf(workspace, 0, window, cx);
}

/// Ask the Files tool for the selection; over pages whose text has not come it asks again shortly.
fn ask_about_pdf(workspace: &mut Workspace, tries: usize, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(asked) = workspace.side.pdf_to_ask(cx) else {
        return;
    };
    match asked {
        PdfAsk::Passage(passage) => {
            if let Some(draft) = draft(&passage) {
                open(workspace, draft, window, cx);
            }
        }
        PdfAsk::Waiting if tries < TEXT_TRIES => {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(TEXT_WAIT).await;
                let _ = this.update_in(cx, |this, window, cx| ask_about_pdf(this, tries + 1, window, cx));
            })
            .detach();
        }
        PdfAsk::Waiting => {
            workspace.show_notice(
                "The PDF is still reading these pages. Ask again in a moment.",
                None,
                nexus_desktop_core::notice::NOTICE,
                cx,
            );
        }
        PdfAsk::Nothing => {
            workspace.show_notice(
                "Select text on a PDF page to ask the agent about it.",
                None,
                nexus_desktop_core::notice::NOTICE,
                cx,
            );
        }
    }
}

/// Open the chat with `draft` waiting, unsent: a side chat beside the open session, or, with none open, the
/// new-session composer holding the draft after whatever was typed there.
fn open(workspace: &mut Workspace, draft: String, window: &mut Window, cx: &mut Context<Workspace>) {
    if matches!(workspace.view, View::Code(_)) {
        workspace.create_side_chat_with_draft(draft, window, cx);
        return;
    }
    workspace.open_new_code(window, cx);
    workspace.composer.text.update(cx, |state, cx| {
        let typed = state.value();
        let end = typed.len();
        let separator = if typed.trim().is_empty() { "" } else { "\n\n" };
        let at = if separator.is_empty() { 0..end } else { end..end };
        state.set_selected_range(at, cx);
        state.replace(format!("{separator}{draft}"), window, cx);
        state.focus(window, cx);
    });
    cx.notify();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::View;
    use core::prelude::v1::test;
    use gpui_kit::{Task, TestAppContext};
    use nexus_desktop_side_chat::fakes::{Rpc, summary};
    use std::{rc::Rc, sync::Arc};

    fn passage() -> PdfPassage {
        PdfPassage {
            text: "Deep networks\ngeneralize.".into(),
            book: "Understanding Deep Learning".into(),
            pages: "p. 56 (file 70)".into(),
            path: "/books/udl.pdf".into(),
        }
    }

    #[test]
    fn the_draft_holds_the_passage_the_printed_and_file_page_the_path_and_the_rule() {
        let draft = draft(&passage()).expect("a draft");
        assert_eq!(
            draft,
            "> Deep networks\n> generalize.\n\n\
             From Understanding Deep Learning, p. 56 (file 70).\n\
             PDF: /books/udl.pdf\n\n\
             Cite the book as [p.N: \"exact words\"] with N the printed page; mark your own claims as yours.\n\n"
        );
    }

    #[test]
    fn a_passage_of_nothing_drafts_nothing() {
        let blank = PdfPassage {
            text: " \n ".into(),
            ..passage()
        };
        assert_eq!(draft(&blank), None);
    }

    fn workspace(
        window: &mut Window,
        cx: &mut Context<Workspace>,
        rpc: &Rpc,
        view: impl FnOnce(&mut Window, &mut Context<Workspace>) -> View,
    ) -> Workspace {
        let gateway = crate::gateway::Gateway::for_view_test(crate::code_run::runtime());
        let (_, events) = futures::channel::mpsc::unbounded();
        let (_, arrivals) = futures::channel::mpsc::unbounded();
        let mut workspace = Workspace::with_machine_source(
            Arc::new(gateway),
            events,
            arrivals,
            false,
            nexus_desktop_sessions::machine_source::MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = Task::ready(());
        workspace.auth = crate::workspace::Auth::SignedIn;
        workspace.side.side_chat_fixture_runs = Some(rpc.runs("machine"));
        workspace.side.side_chat_fixture_guard = Some(Rc::new(|| true));
        workspace.view = view(window, cx);
        workspace
    }

    #[gpui_kit::test]
    fn with_a_session_open_it_opens_a_side_chat_with_the_draft_waiting_unsent(cx: &mut TestAppContext) {
        let _agents = crate::code_run::fixture_agents(vec![]);
        cx.update(gpui_kit::init);
        let rpc = Rpc::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            workspace(window, cx, &rpc, |window, cx| {
                View::Code(crate::workspace::code_view::new_code_view("parent".into(), window, cx))
            })
        });
        let draft = draft(&passage()).unwrap();
        workspace.update_in(cx, |workspace, window, cx| open(workspace, draft.clone(), window, cx));
        cx.run_until_parked();
        let create = rpc.take("wb_side_chat");
        assert_eq!(create.args["threadId"], "parent");
        create
            .answer
            .send(Ok(serde_json::to_value(summary("created", "parent")).unwrap()))
            .unwrap();
        cx.run_until_parked();
        assert_eq!(rpc.count("wb_send_files"), 0, "nothing is sent");
        rpc.poll("created", "parent");
        cx.run_until_parked();
        let chat = workspace.read_with(cx, |workspace, _| {
            workspace.open_side_chat().expect("the side chat opens")
        });
        chat.read_with(cx, |chat, cx| {
            assert_eq!(chat.input().read(cx).value().as_ref(), draft);
        });
        assert_eq!(rpc.count("wb_send_files"), 0);
    }

    #[gpui_kit::test]
    fn with_no_session_open_it_still_opens_a_chat_composer_with_the_draft(cx: &mut TestAppContext) {
        let _agents = crate::code_run::fixture_agents(vec![]);
        cx.update(gpui_kit::init);
        let rpc = Rpc::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| workspace(window, cx, &rpc, |_, _| View::Chat));
        let draft = draft(&passage()).unwrap();
        workspace.update_in(cx, |workspace, window, cx| open(workspace, draft.clone(), window, cx));
        cx.run_until_parked();
        workspace.read_with(cx, |workspace, cx| {
            assert!(matches!(workspace.view, View::NewCode), "the new-session screen opens");
            assert_eq!(workspace.composer.text.read(cx).value().as_ref(), draft);
        });
        assert_eq!(rpc.count("wb_side_chat"), 0, "no session to hang a side chat on");
        // A second ask goes in after what is there.
        workspace.update_in(cx, |workspace, window, cx| {
            open(workspace, "> more\n\n".into(), window, cx)
        });
        workspace.read_with(cx, |workspace, cx| {
            assert_eq!(
                workspace.composer.text.read(cx).value().as_ref(),
                format!("{draft}\n\n> more\n\n")
            );
        });
    }
}
