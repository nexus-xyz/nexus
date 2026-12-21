//! The new design's rail (Settings › Appearance › New design): a column of tabs at the sidebar's left edge. The tab
//! picked chooses the one list the sidebar shows beside the rail. Work holds the projects, sections, bots and sessions;
//! Chat holds the chats; Inbox, Board and Artifacts hold their own lists. The app draws it (`sidebar_rail.rs`).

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
    Board,
    Artifacts,
}

impl RailTab {
    /// The tabs in the rail's order, top to bottom.
    pub const ALL: [RailTab; 5] = [
        RailTab::Work,
        RailTab::Chat,
        RailTab::Inbox,
        RailTab::Board,
        RailTab::Artifacts,
    ];

    pub fn label(self) -> &'static str {
        match self {
            RailTab::Work => "Work",
            RailTab::Chat => "Chat",
            RailTab::Inbox => "Inbox",
            RailTab::Board => "Board",
            RailTab::Artifacts => "Artifacts",
        }
    }

    pub fn icon(self) -> Lucide {
        match self {
            RailTab::Work => Lucide::House,
            RailTab::Chat => Lucide::MessageCircle,
            RailTab::Inbox => Lucide::Inbox,
            RailTab::Board => Lucide::Kanban,
            RailTab::Artifacts => Lucide::FileText,
        }
    }

    /// The page a tab opens in the main pane as it is picked, when it has one. Work and Chat only change the list.
    pub fn opens(self) -> Option<SidebarEvent> {
        match self {
            RailTab::Inbox => Some(SidebarEvent::OpenInbox),
            RailTab::Artifacts => Some(SidebarEvent::OpenLibrary),
            RailTab::Board => Some(SidebarEvent::OpenChannels),
            RailTab::Work | RailTab::Chat => None,
        }
    }

    /// The inbox, the board and the artifacts all belong to a signed-in account.
    fn needs_account(self) -> bool {
        matches!(self, RailTab::Inbox | RailTab::Board | RailTab::Artifacts)
    }
}

/// Only a signed-in account with a matching Board can open its channel list.
pub fn shown(account: bool, board: bool) -> Vec<RailTab> {
    RailTab::ALL
        .into_iter()
        .filter(|tab| account || !tab.needs_account())
        .filter(|tab| *tab != RailTab::Board || board)
        .collect()
}

/// Use Work if the picked tab disappears on sign-out or an organization change.
pub fn showing(picked: RailTab, account: bool, board: bool) -> RailTab {
    if shown(account, board).contains(&picked) {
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
    /// Pick rail tab `tab`: its list shows, and the page it opens is asked of the window.
    pub fn pick_rail(&mut self, tab: RailTab, cx: &mut Context<Sidebar>) {
        self.rail = tab;
        if let Some(event) = tab.opens() {
            cx.emit(event);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{RailTab, SidebarEvent, letter, showing, shown};

    #[test]
    fn signed_out_the_rail_drops_the_accounts_tabs_and_shows_work_for_them() {
        assert_eq!(shown(false, false), vec![RailTab::Work, RailTab::Chat]);
        assert_eq!(shown(true, true), RailTab::ALL);
        assert_eq!(showing(RailTab::Inbox, false, false), RailTab::Work);
        assert_eq!(showing(RailTab::Inbox, true, false), RailTab::Inbox);
    }

    #[test]
    fn only_a_signed_in_board_can_open_the_channel_list() {
        for (account, board) in [(false, true), (false, false), (true, false)] {
            assert!(!shown(account, board).contains(&RailTab::Board));
            assert_eq!(showing(RailTab::Board, account, board), RailTab::Work);
        }
        assert_eq!(showing(RailTab::Board, true, true), RailTab::Board);
        assert!(matches!(RailTab::Board.opens(), Some(SidebarEvent::OpenChannels)));
    }

    #[test]
    fn a_projects_letter_skips_marks_and_is_upper_case() {
        assert_eq!(letter("nexus"), Some('N'));
        assert_eq!(letter("_opencode-plugins"), Some('O'));
        assert_eq!(letter("--"), None);
    }
}
