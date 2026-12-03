//! The window's own state for its projects, held by `OrgScope` (`org_scope.rs`): a Gateway project's name being edited
//! in its row (`gateway_rows.rs`). `leave_org` replaces it, so nothing of the old organization's projects stays open.

use super::gateway_rows::ProjectRenaming;

#[derive(Default)]
pub(super) struct ProjectUi {
    /// A Gateway project's name being edited in its row.
    pub renaming: Option<ProjectRenaming>,
}
