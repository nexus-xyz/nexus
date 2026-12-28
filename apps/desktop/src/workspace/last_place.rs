//! The app window's places as Nexus UI paths (`/app/<org>/<page>`), and where a window lands when an account arrives.
//!
//! A launch always opens New session, the home, with the remembered project: the window builds itself there as its
//! data arrives (`startup.rs`), and the session the person left is one click away in the sidebar and under "Pick up
//! where you left off". A sign-in to another Gateway or organization lands the same way, unless the person opened
//! something meanwhile ([`lands`]). The place each app window visits is still written to this build's settings file
//! (`last_place` in `services/paths.rs`), but nothing opens it at launch any more.
//!
//! The Nexus app keeps its path in its webview's local storage, which no other process reads, so the two apps keep
//! their own (as `cloneParent`).

use super::{Place, SettingsSection, Workspace};
#[cfg(test)]
use crate::model::SessionSummary;
#[cfg(test)]
use crate::pages::PageId;
use gpui_kit::*;

/// Settings' sections drawn by the workspace itself, by their page.
const SECTIONS: [(SettingsSection, &str); 6] = [
    (SettingsSection::Appearance, "/settings/appearance"),
    (SettingsSection::Notifications, "/settings/notifications"),
    (SettingsSection::ApiKeys, "/settings/api-keys"),
    (SettingsSection::Shortcuts, "/settings/shortcuts"),
    (SettingsSection::Account, "/settings/account"),
    (SettingsSection::LocalProviders, "/settings/local-providers"),
];

/// The page of `place` under its organization: Nexus UI's path where it has one.
pub(super) fn page_of(place: &Place) -> String {
    match place {
        Place::Chat(None) => "/".into(),
        Place::Chat(Some(session)) => format!("/sessions/{}", session.id),
        Place::Code(id) => format!("/code/{id}"),
        Place::NewCode => "/code".into(),
        Place::Library => "/library".into(),
        Place::Inbox => "/notifications".into(),
        Place::Docs(path) => format!("/docs/{}", path.trim_start_matches('/')),
        Place::Issues => "/issues".into(),
        Place::SettingsField(section, anchor) => format!("/settings/{}#{anchor}", section.dest().slug()),
        Place::Settings(SettingsSection::Page(id)) | Place::Page(id) => format!("/{}", id.web_path()),
        Place::Settings(SettingsSection::GatewayLink(dest)) => format!("/settings/{}", dest.slug()),
        Place::Settings(SettingsSection::Assistant) => "/settings/assistant".into(),
        Place::Settings(SettingsSection::AssistantView(part)) => format!("/settings/assistant#{}", part.anchor()),
        Place::Settings(section) => SECTIONS
            .iter()
            .find(|(known, _)| known == section)
            .map_or("/settings/appearance", |(_, page)| page)
            .into(),
        Place::Models => "/models".into(),
        Place::Pull(id) => format!("/code/{id}/pull"),
        Place::Resources => RESOURCES.into(),
    }
}

/// The Resources page's path: the desktop's own, as Nexus UI has none.
const RESOURCES: &str = "/resources";

/// The place at `page` ([`page_of`]'s), with the chat's `title`. None for a page this build does not know. Only
/// tests read pages back now: a launch no longer opens the place it kept.
#[cfg(test)]
pub(super) fn place_of(page: &str, title: Option<&str>) -> Option<Place> {
    if let Some((section, anchor)) = super::settings_registry::resolve_field(page) {
        return Some(Place::SettingsField(section, anchor));
    }
    if let Some(section) = super::settings_registry::resolve_local_gateway_link(page) {
        return Some(Place::Settings(section));
    }
    // An Assistant view inside Settings is named by its anchor, which the page below drops.
    if let Some(section @ SettingsSection::AssistantView(_)) = super::settings_registry::resolve(page) {
        return Some(Place::Settings(section));
    }
    let page = page.split(['?', '#']).next().unwrap_or_default();
    let place = match page {
        "/" => Place::Chat(None),
        "/code" => Place::NewCode,
        "/library" => Place::Library,
        "/notifications" => Place::Inbox,
        "/models" => Place::Models,
        "/issues" => Place::Issues,
        RESOURCES => Place::Resources,
        // The docs' home: the trailing `/` goes when the path is read (`split_org_path`).
        "/docs" => Place::Docs(String::new()),
        _ => {
            if let Some(id) = page.strip_prefix("/sessions/").filter(|id| one_segment(id)) {
                Place::Chat(Some(SessionSummary {
                    id: id.to_string(),
                    title: title.unwrap_or("Session").to_string(),
                    day: None,
                    at_ms: None,
                }))
            } else if let Some(rest) = page.strip_prefix("/code/") {
                match rest.strip_suffix("/pull") {
                    Some(id) if one_segment(id) => Place::Pull(id.to_string()),
                    _ if one_segment(rest) => Place::Code(rest.to_string()),
                    _ => return None,
                }
            } else if let Some(path) = page.strip_prefix("/docs/") {
                Place::Docs(path.to_string())
            } else if let Some((section, _)) = SECTIONS.iter().find(|(_, known)| *known == page) {
                Place::Settings(*section)
            } else if let Some((section, anchor)) = super::settings_registry::resolve_field(page) {
                Place::SettingsField(section, anchor)
            } else if let Some(section) = super::settings_registry::resolve(page) {
                // The shared map's addresses: `/settings/computer`, `/settings/integrations`, `/keys`…
                Place::Settings(section)
            } else {
                let id = PageId::from_web_path(page)?;
                if id.is_place() {
                    Place::Page(id)
                } else {
                    Place::Settings(SettingsSection::Page(id))
                }
            }
        }
    };
    Some(place)
}

#[cfg(test)]
fn one_segment(id: &str) -> bool {
    !id.is_empty() && !id.contains('/')
}

/// Whether a window lands on New session when the account for `org` arrives, `before` being the organization it
/// showed (None at launch, after a Gateway switch, a sign-out or an organization switch). It lands only on a sign-in
/// to another Gateway or organization, and only while it shows the empty chat (`idle`), so it never replaces what the
/// person opened meanwhile.
pub(super) fn lands(before: Option<&str>, org: &str, idle: bool) -> bool {
    before != Some(org) && idle
}

impl Workspace {
    /// Keep `place` as the next launch's (an app window's, once the organization is known).
    pub(super) fn remember_place(&self, place: &Place, cx: &App) {
        if self.panel {
            return;
        }
        let Some(account) = self.org_scope.account(cx) else {
            return;
        };
        let (title, machine) = match place {
            Place::Chat(Some(session)) => (Some(session.title.clone()), false),
            Place::Code(id) | Place::Pull(id) => (
                None,
                self.session_by_id(id).is_some_and(|session| session.machine.is_some()),
            ),
            _ => (None, false),
        };
        let place = crate::paths::LastPlace {
            path: nexus_desktop_core::last_path::app_path(&account.org, &page_of(place)),
            title,
            machine,
        };
        #[cfg(test)]
        if let Some(sink) = &self.journal.place_sink {
            sink.borrow_mut().push(place);
            return;
        }
        crate::paths::save_last_place(&place);
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn every_place_comes_back_from_its_page() {
        let chat = SessionSummary {
            id: "c_1".into(),
            title: "Fix the login".into(),
            day: None,
            at_ms: None,
        };
        let places = [
            Place::Chat(None),
            Place::Chat(Some(chat)),
            Place::Code("t_1".into()),
            Place::NewCode,
            Place::Library,
            Place::Inbox,
            Place::Docs("guides/quickstart".into()),
            Place::Docs(String::new()),
            Place::Issues,
            Place::SettingsField(SettingsSection::Appearance, "text-size"),
            Place::SettingsField(SettingsSection::Page(PageId::Worktrees), "branch-prefix"),
            Place::Settings(SettingsSection::Appearance),
            Place::Settings(SettingsSection::Notifications),
            Place::Settings(SettingsSection::ApiKeys),
            Place::Settings(SettingsSection::Shortcuts),
            Place::Settings(SettingsSection::Account),
            Place::Settings(SettingsSection::Page(PageId::Devices)),
            Place::Settings(SettingsSection::Assistant),
            Place::Settings(SettingsSection::AssistantView(
                crate::pages::assistant_views::Part::Vault,
            )),
            Place::Models,
            Place::Page(PageId::Usage),
            Place::Pull("t_1".into()),
        ];
        for place in places {
            let page = page_of(&place);
            assert_eq!(place_of(&page, Some("Fix the login")), Some(place), "{page}");
        }
    }

    /// A place kept before the proactivity view was removed opens the Assistant's settings, not a dead view.
    #[test]
    fn a_kept_proactivity_view_opens_the_assistants_settings() {
        assert_eq!(
            place_of("/settings/assistant#proactivity", None),
            Some(Place::Settings(SettingsSection::Assistant))
        );
    }

    #[test]
    fn a_launch_or_a_sign_in_elsewhere_lands_on_new_session() {
        // A launch's first account, and the first after a Gateway switch, a sign-out or an organization switch.
        assert!(lands(None, "acme", true));
        // An organization moved to without clearing the account (a pinned organization).
        assert!(lands(Some("solo"), "acme", true));
        // The same organization read again stays where it is.
        assert!(!lands(Some("acme"), "acme", true));
        // Something the person opened meanwhile is never replaced.
        assert!(!lands(None, "acme", false));
    }

    #[test]
    fn a_page_this_build_does_not_draw_opens_the_home() {
        assert_eq!(place_of("/spend/calls/x", None), None);
        assert_eq!(place_of("/code/a/b", None), None);
        assert_eq!(place_of("/sessions/", None), None);
        // A chat kept without its title still opens.
        assert!(matches!(place_of("/sessions/c_9?x=1", None), Some(Place::Chat(Some(chat))) if chat.id == "c_9"));
    }
}
