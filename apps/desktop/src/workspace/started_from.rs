//! "Started from “Fix the login”" beside an open session's title, for a subsession another session started
//! (`start_session`, its `parent_thread_id`). A click opens that session. The sidebar nests a subsession under its
//! starter only when both share a project (`session_tree.rs`); this line names the starter either way. A sub-agent is
//! its agent's own helper inside the session, never a session of its own, so it has no such line.
//!
//! The rule is [`started_from`]; the top bar draws it (`code_title.rs`).

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::cross_project::shorten;
use super::{Workspace, glyph};
use crate::code::CodeSession;
use crate::palette::Palette;

/// The most characters the starter's title takes in the line.
const TITLE_BUDGET: usize = 40;

/// What the line says, and the session a click opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StartedFrom {
    pub line: String,
    /// The starter, while the app lists it; None leaves the line as plain text.
    pub open: Option<String>,
}

/// The line for `session`, given its starter as the app lists it (`parent`). None for a session no other one
/// started, and for a side chat: its parent is the session it sits beside.
pub(super) fn started_from(session: &CodeSession, parent: Option<&CodeSession>) -> Option<StartedFrom> {
    let id = session.parent.as_deref().filter(|id| *id != session.id)?;
    if session.side_chat {
        return None;
    }
    let parent = parent.filter(|parent| parent.id == id);
    let title = parent
        .map(|parent| parent.title.trim())
        .filter(|title| !title.is_empty())
        .map_or_else(
            || "another session".to_string(),
            |title| format!("“{}”", shorten(title, TITLE_BUDGET)),
        );
    Some(StartedFrom {
        line: format!("Started from {title}"),
        open: parent.map(|parent| parent.id.clone()),
    })
}

/// The quiet tag beside the title: an arrow back and the line. A listed starter opens on click.
pub(super) fn started_from_tag(link: StartedFrom, palette: Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let tag = h_flex()
        .id("title-started-from")
        .debug_selector(|| "title-started-from".into())
        .flex_none()
        .gap(px(4.))
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(palette.faint)
        .child(glyph(Lucide::CornerUpLeft, palette.faint).size(px(12.)))
        .child(div().max_w(px(260.)).truncate().child(link.line));
    match link.open {
        Some(id) => tag
            .cursor_pointer()
            .hover(|style| style.text_color(palette.foreground).underline())
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.open_code(&id, window, cx);
            }))
            .into_any_element(),
        None => tag.into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // `gpui_kit::*` brings GPUI's own `test` attribute: the standard one is meant here.
    use core::prelude::v1::test;

    fn session(id: &str, title: &str, parent: Option<&str>) -> CodeSession {
        let mut thread: nexus_workbench::event::ThreadSummary = serde_json::from_value(serde_json::json!({
            "id": id, "projectId": "p", "title": title, "agent": "claude", "model": null, "permissionMode": "default",
            "via": "nexus", "status": "idle", "costUsd": 0.0, "nexusSessions": [], "contextTokens": null,
            "contextWindow": null, "createdAt": 0, "updatedAt": 1, "archived": false,
        }))
        .expect("thread");
        thread.parent_thread_id = parent.map(str::to_string);
        CodeSession::of(thread)
    }

    #[test]
    fn a_subsession_names_its_starter_and_opens_it() {
        let lead = session("lead", "Fix the login", None);
        let child = session("child", "Write the tests", Some("lead"));
        assert_eq!(
            started_from(&child, Some(&lead)),
            Some(StartedFrom {
                line: "Started from “Fix the login”".into(),
                open: Some("lead".into()),
            })
        );
        assert_eq!(started_from(&lead, None), None, "no session started it");
    }

    #[test]
    fn a_starter_the_app_does_not_list_is_named_without_a_link() {
        let child = session("child", "Write the tests", Some("gone"));
        let other = session("other", "Something else", None);
        let unlinked = Some(StartedFrom {
            line: "Started from another session".into(),
            open: None,
        });
        assert_eq!(started_from(&child, None), unlinked);
        assert_eq!(started_from(&child, Some(&other)), unlinked, "not its starter");
    }

    #[test]
    fn a_side_chat_and_a_self_link_have_no_line() {
        let lead = session("lead", "Fix the login", None);
        let mut side = session("side", "Ask", Some("lead"));
        side.side_chat = true;
        assert_eq!(started_from(&side, Some(&lead)), None);
        let looped = session("loop", "Odd", Some("loop"));
        assert_eq!(started_from(&looped, Some(&looped)), None);
    }

    #[test]
    fn a_long_starter_title_is_cut() {
        let lead = session("lead", &"a".repeat(80), None);
        let child = session("child", "Child", Some("lead"));
        let line = started_from(&child, Some(&lead)).unwrap().line;
        assert!(line.ends_with("…”"), "{line}");
        assert!(line.chars().count() <= "Started from “”".chars().count() + TITLE_BUDGET);
    }
}
