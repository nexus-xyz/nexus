//! A cloud session not made yet: its machine may be up, but its agent has not started (it waits on sign-in, for one).
//! Its view is a draft, so the Workbench's scope is its project's (`side_scope`), and a shell there would open on this
//! computer while the person believes it runs on the machine. Until the session is made, its terminal opens nothing and
//! says why; once it is made, its Commands are the machine's.

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{View, Workspace};
use crate::i18n::tr;
use crate::palette::Palette;

/// Why a terminal opens nothing for a cloud session not made yet.
pub(super) const NO_SHELL: &str = "This session runs on a cloud machine. Its shell opens here once the session starts.";

/// Whether the open view is a cloud session not made yet.
pub(super) fn open(workspace: &Workspace) -> bool {
    matches!(&workspace.view, View::Code(view)
        if view.is_draft() && view.pending.as_ref().is_some_and(|pending| pending.cloud.is_some()))
}

/// What the Terminal tab shows instead of a shell, while the open view is a cloud session not made yet.
pub(super) fn tab(workspace: &Workspace, palette: Palette) -> Option<AnyElement> {
    open(workspace).then(|| {
        crate::side::note(tr(NO_SHELL), palette)
            .debug_selector(|| "cloud-unmade-terminal".into())
            .into_any_element()
    })
}
