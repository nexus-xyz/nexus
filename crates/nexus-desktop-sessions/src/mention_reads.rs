//! What the "@" and "#" menus read on this computer (`nexus_desktop_composer::mention`): a folder's files,
//! and its repository's open pull requests with the person's own `gh` or `glab`.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{App, Task};
use nexus_session_types::source_host::PullRequestInfo;

/// The files git knows of in `folder`, less what .gitignore hides (`files::list`). Reads the disk.
pub fn files(folder: PathBuf, cx: &App) -> Task<Arc<Vec<String>>> {
    cx.background_executor().spawn(async move {
        nexus_workbench::files::list(&folder)
            .map(|list| list.files)
            .unwrap_or_default()
    })
}

/// The open pull requests of `folder`'s repository. Runs a command.
pub fn pull_requests(folder: PathBuf, cx: &App) -> Task<Vec<PullRequestInfo>> {
    cx.background_executor().spawn(async move {
        let path = crate::code_run::agent_env().remove("PATH").unwrap_or_default();
        nexus_workbench::mentions::pull_requests(&folder, &path).unwrap_or_default()
    })
}
