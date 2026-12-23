//! The new design's rail (Settings › Appearance › New design): a column of tabs at the sidebar's left edge. The tab
//! picked chooses the one list the sidebar shows beside the rail. Work holds the projects, sections, bots and sessions;
//! Chat holds the conversations, with people and with Nexus; Inbox and Artifacts hold their own lists. The app draws it (`sidebar_rail.rs`).

use gpui_kit::Context;
use gpui_kit::assets::IconName as Lucide;

use crate::view::{Sidebar, SidebarEvent};

/// A tab of the rail. Work is picked when the sidebar is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RailTab {
    #[default]
    Work,
    Chat,
    Inbox,
    Artifacts,
}

impl RailTab {
    /// The tabs in the rail's order, top to bottom.
    pub const ALL: [RailTab; 4] = [RailTab::Work, RailTab::Chat, RailTab::Inbox, RailTab::Artifacts];

    pub fn label(self) -> &'static str {
        match self {
            RailTab::Work => "Work",
            RailTab::Chat => "Chat",
            RailTab::Inbox => "Inbox",
            RailTab::Artifacts => "Artifacts",
        }
    }

    pub fn icon(self) -> Lucide {
        match self {
            RailTab::Work => Lucide::House,
            RailTab::Chat => Lucide::MessageCircle,
            RailTab::Inbox => Lucide::Inbox,
            RailTab::Artifacts => Lucide::FileText,
        }
    }

    /// What a tab asks of the window as it is picked: its page, or for Chat the conversation last open. Work gives
    /// back what a conversation covered.
    pub fn opens(self) -> SidebarEvent {
        match self {
            RailTab::Work => SidebarEvent::LeaveChannels,
            RailTab::Chat => SidebarEvent::ResumeChat,
            RailTab::Inbox => SidebarEvent::OpenInbox,
            RailTab::Artifacts => SidebarEvent::OpenLibrary,
        }
    }

    /// The inbox and the artifacts belong to a signed-in account.
    fn needs_account(self) -> bool {
        matches!(self, RailTab::Inbox | RailTab::Artifacts)
    }
}

pub fn shown(account: bool) -> Vec<RailTab> {
    RailTab::ALL
        .into_iter()
        .filter(|tab| account || !tab.needs_account())
        .collect()
}

/// Use Work if the picked tab disappears on sign-out.
pub fn showing(picked: RailTab, account: bool) -> RailTab {
    if shown(account).contains(&picked) {
        picked
    } else {
        RailTab::Work
    }
}

/// The letter that stands for a project beside a session filed in a section: the first letter or digit of its name,
/// upper case. None when the name has none.
pub fn letter(name: &str) -> Option<char> {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .and_then(|c| c.to_uppercase().next())
}

impl Sidebar {
    /// Pick rail tab `tab`: its list shows, and what it opens is asked of the window.
    pub fn pick_rail(&mut self, tab: RailTab, cx: &mut Context<Sidebar>) {
        self.rail = tab;
        cx.emit(tab.opens());
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{RailTab, letter, showing, shown};

    #[test]
    fn signed_out_the_rail_drops_the_accounts_tabs_and_shows_work_for_them() {
        assert_eq!(shown(false), vec![RailTab::Work, RailTab::Chat]);
        assert_eq!(shown(true), RailTab::ALL);
        assert_eq!(showing(RailTab::Inbox, false), RailTab::Work);
        assert_eq!(showing(RailTab::Inbox, true), RailTab::Inbox);
    }

    #[test]
    fn a_projects_letter_skips_marks_and_is_upper_case() {
        assert_eq!(letter("nexus"), Some('N'));
        assert_eq!(letter("_opencode-plugins"), Some('O'));
        assert_eq!(letter("--"), None);
    }
}
