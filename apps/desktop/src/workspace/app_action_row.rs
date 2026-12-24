//! An agent's app action in a Code session (`nexus_desktop_transcript::app_action_row` draws it). The window adds what
//! only it knows: the sessions' titles now, Undo while the workbench still keeps the change's undo, a click that opens
//! a session the action touched, and the fold's open state.

use gpui_kit::*;
use nexus_desktop_transcript::app_action_row::{Clicks, OpenClick, UndoLook, app_action_row, words};
use nexus_workbench::app_actions::KEEP;
use nexus_workbench::event::AppActionNotice;

use super::{View, Workspace};
use crate::palette::Palette;

/// What the row offers for the change's undo at `now_ms`. The workbench keeps an undo for [`KEEP`], and a restart
/// forgets it: Undo then answers that it is gone, in the window's notice.
pub(super) fn undo_look(notice: &AppActionNotice, undone: bool, now_ms: i64) -> UndoLook {
    let keep = i64::try_from(KEEP.as_millis()).unwrap_or(i64::MAX);
    match (undone, &notice.undo) {
        (true, _) => UndoLook::Undone,
        (false, Some(_)) if now_ms < notice.at_ms.saturating_add(keep) => UndoLook::Offer,
        _ => UndoLook::Quiet,
    }
}

/// Which row of the transcript, and of which session: the session whose agent ran the action.
pub(super) struct At<'a> {
    pub ix: usize,
    pub thread_id: &'a str,
    pub open: bool,
}

/// The row of app action `notice`. `undone`: the agent's later `app.undo` row took it back, or the person undid it from
/// this window.
pub(super) fn app_action(
    workspace: &Workspace,
    at: At<'_>,
    notice: &AppActionNotice,
    undone: bool,
    palette: Palette,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let At { ix, thread_id, open } = at;
    // Only a session action's ids are sessions this window can name and open.
    let sessions = notice.action.starts_with("session.");
    let said = words(notice, |id| {
        sessions
            .then(|| workspace.session_by_id(id).map(|session| session.title.clone()))
            .flatten()
    });
    let opens: Vec<Option<OpenClick>> = said
        .rows
        .iter()
        .map(|(id, _)| {
            let id = id.clone();
            (sessions && workspace.session_by_id(&id).is_some()).then(|| {
                Box::new(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_code(&id, window, cx)))
                    as OpenClick
            })
        })
        .collect();
    let undo = notice.undo.clone().map(|token| {
        let thread_id = thread_id.to_string();
        cx.listener(move |this, _: &ClickEvent, _, cx| this.undo_app_action(&thread_id, token.clone(), cx))
    });
    let at = notice.at_ms;
    let toggle = cx.listener(move |this, _: &ClickEvent, _, cx| {
        if let View::Code(view) = &mut this.view {
            if !view.open_app_actions.remove(&at) {
                view.open_app_actions.insert(at);
            }
            view.list.remeasure_items(ix..ix + 1);
            cx.notify();
        }
    });
    app_action_row(
        ix,
        &said,
        open,
        undo_look(notice, undone, nexus_workbench::now_ms()),
        palette,
        Clicks {
            toggle: Some(toggle),
            undo,
            open: opens,
        },
    )
}

#[cfg(test)]
mod tests {
    use nexus_desktop_transcript::app_action_row::UndoLook;
    use nexus_workbench::app_actions::KEEP;
    use nexus_workbench::event::AppActionNotice;

    use super::undo_look;

    fn notice(undo: Option<&str>) -> AppActionNotice {
        AppActionNotice {
            action: "session.archive".into(),
            done: "archived 2 sessions".into(),
            targets: Vec::new(),
            undo: undo.map(Into::into),
            undoes: None,
            at_ms: 1_000,
        }
    }

    #[test]
    fn undo_shows_while_the_workbench_keeps_it_and_not_after() {
        let keep = KEEP.as_millis() as i64;
        let kept = notice(Some("u_1"));
        assert_eq!(undo_look(&kept, false, 1_000 + keep - 1), UndoLook::Offer);
        assert_eq!(undo_look(&kept, false, 1_000 + keep), UndoLook::Quiet, "run out");
        assert_eq!(undo_look(&kept, true, 1_001), UndoLook::Undone);
        assert_eq!(undo_look(&notice(None), false, 1_001), UndoLook::Quiet, "no undo");
    }
}
