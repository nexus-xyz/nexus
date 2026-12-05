//! The window's own state for its projects, held by `OrgScope` (`org_scope.rs`): a Gateway project's name being edited
//! in its row (`gateway_rows.rs`), a section's name being edited in its head (`sidebar_sections.rs`), and the project
//! page over the main area (`project_page/`). `leave_org` replaces it,
//! so nothing of the old organization's projects stays open.
//!
//! The page takes the main area until Esc, its X, or another view: then the view under it shows again, as it was. The
//! window opens it from a project menu's Members, Setup and Secrets, and from a row's status chip (`projects_mode.rs`,
//! `Workspace::open_project_page` in `org_scope.rs`).

use gpui_kit::*;

use super::gateway_rows::ProjectRenaming;
use super::project_page::{ProjectPage, Target};
use super::projects_mode::Cloud;

#[derive(Default)]
pub(super) struct ProjectUi {
    /// A Gateway project's name being edited in its row.
    pub renaming: Option<ProjectRenaming>,
    /// A section's name being edited in its head (`sidebar_sections.rs`).
    pub section_renaming: Option<super::sidebar_sections::SectionRenaming>,
    /// The open project page, and the window's watch on its events.
    page: Option<(Entity<ProjectPage>, Subscription)>,
}

impl ProjectUi {
    /// The open project page.
    pub fn page(&self) -> Option<&Entity<ProjectPage>> {
        self.page.as_ref().map(|(page, _)| page)
    }

    /// Show `page` over the main area, in place of any page open before.
    pub fn open(&mut self, page: Entity<ProjectPage>, subscription: Subscription) {
        self.page = Some((page, subscription));
    }

    /// Close the page. True when one was open.
    pub fn close(&mut self) -> bool {
        self.page.take().is_some()
    }

    /// The open page as the main area, unless the main area moved to another view since it opened (`under` is what it
    /// shows now), or the mode changed under it (a Local page when projects come on, a Gateway page when they go off):
    /// either closes it.
    pub fn shown(&mut self, under: u64, cloud: Option<Cloud>, cx: &App) -> Option<AnyElement> {
        let page = self.page()?.clone();
        let local_page = matches!(page.read(cx).target, Target::Local { .. });
        let mode_moved = match cloud {
            Some(Cloud::Available) => local_page,
            Some(Cloud::Unavailable(_)) => !local_page,
            None => true,
        };
        if mode_moved || page.read(cx).under != under {
            self.page = None;
            return None;
        }
        Some(div().size_full().child(page).into_any_element())
    }
}
