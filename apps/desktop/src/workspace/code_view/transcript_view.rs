//! The open Code session's transcript as a view of its own, cached where the transcript sits (`code_view.rs`).
//!
//! A streamed answer, a tool's output or a new permission request lands in the transcript. Those notify this view
//! (`Workspace::notify_code_view`), not the Workspace. GPUI still draws the views above it, the main area and the
//! Workspace, but the views that observe the Workspace (the sidebar, the chat's transcript) keep their last frame.
//!
//! What the person asks of the session from here goes to the Workspace as a typed event ([`CodeViewEvent`]).
//!
//! Next step: the transcript's state (`CodeView`, in `View::Code`) moves into this entity, and its rows draw in its
//! own context. Until then it draws through the Workspace, as the pane before it did (`pane.rs`).

use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

#[cfg(test)]
use super::super::pane::Region;
use super::super::pane::redraw_when_followed;
use super::super::{View, Workspace};
use crate::palette::Palette;

/// What the person asked of the open Code session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::workspace) enum CodeViewEvent {
    /// Open `path` at `line` in the saved editor; a failure shows under call `call`'s row.
    OpenFile {
        call: String,
        path: String,
        line: Option<u32>,
    },
    /// Allow tool request `request` once.
    Approve { request: String },
    /// Deny tool request `request`.
    Deny { request: String },
    /// Stop session `thread` and what its crew still runs.
    Stop { thread: String },
}

pub(in crate::workspace) struct CodeTranscript {
    workspace: WeakEntity<Workspace>,
    /// Any change to the Workspace may change what the transcript shows (a fold, a hover, the theme).
    _workspace_changed: Subscription,
}

impl EventEmitter<CodeViewEvent> for CodeTranscript {}

impl CodeTranscript {
    pub(in crate::workspace) fn new(workspace: &Entity<Workspace>, cx: &mut Context<Self>) -> CodeTranscript {
        CodeTranscript {
            workspace: workspace.downgrade(),
            _workspace_changed: cx.observe(workspace, |_, _, cx| cx.notify()),
        }
    }
}

impl Render for CodeTranscript {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        super::super::pane::drawn::record(Region::CodeTranscript);
        let Some(workspace) = self.workspace.upgrade() else {
            return div().into_any_element();
        };
        workspace.update(cx, |workspace, cx| {
            let View::Code(view) = &workspace.view else {
                return div().into_any_element();
            };
            let palette = Palette::for_choice(workspace.theme, window.appearance());
            // A column the size of the view, so the transcript's `flex_1` fills it.
            v_flex()
                .size_full()
                .child(workspace.render_code_scroll(view, palette, cx))
                .child(redraw_when_followed(&view.list))
                .into_any_element()
        })
    }
}
