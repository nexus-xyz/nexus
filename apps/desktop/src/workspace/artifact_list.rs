//! The Artifacts tab with no artifact open: the Library page (`library_view.rs`), fit to the Workbench. Before, the
//! tab showed only while an artifact was open, then a list of its own, so a session whose page was closed had no way
//! back to it from the Workbench, and the Workbench browsed artifacts another way than the sidebar's Artifacts page.
//!
//! The page keeps the Library's state (tab, kind, search), with its toolbar on two rows and no title. In a session
//! that made artifacts a This session line sits under the toolbar, on until Show all clears it for that session: the
//! Library's rows for the session's pages, its pages the lists do not hold yet, then the images and videos it saved
//! (those only here, under All and My drafts). This file reads the session's artifacts and picks those lines.
//!
//! A line's ⋯: a Library row's is the Library's (`library_actions.rs`); a page the lists do not hold has Open, Share…
//! and its card's More actions (`page_card_menu.rs`); an image or a video has Open, Open with default app and
//! Download…, as the open media's ⋯ (`artifact_media.rs`). An open artifact's header leads with ‹, back to the page
//! (`page_header.rs`). The session's artifacts are read again only when the scope or its transcript changes, not as
//! the page draws: listing walks the session's blocks.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::Icon;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;

use super::artifact_switcher::SessionArtifact;
use super::page_card::CardShare;
use super::page_card_menu::card_actions;
use super::side_pane::SidePane;
use super::{View, Workspace};
use crate::code::Block;
use crate::library::{Action, Kind, Lists, Open, Row, Tab};

/// What the session was read for: the scope's key, its transcript's length and the last block's, so an answer that
/// grows names its media as it streams.
type ReadKey = (String, usize, usize);

/// What the session was read for, in scope `scope` (`Scope::artifact_key`) showing `view`, whose chat has
/// `chat_entries`: None outside a chat or a Code session.
pub(super) fn read_key(scope: String, view: &View, chat_entries: usize) -> Option<ReadKey> {
    let (length, last) = match view {
        View::Code(view) => (
            view.blocks.len(),
            match view.blocks.last() {
                Some(Block::Text(text)) => text.len(),
                _ => 0,
            },
        ),
        View::Chat => (chat_entries, 0),
        _ => return None,
    };
    Some((scope, length, last))
}

/// The session's artifacts, and what they were last read for.
#[derive(Default)]
pub(super) struct SessionRead {
    read: Option<ReadKey>,
    rows: Vec<SessionArtifact>,
}

impl SessionRead {
    /// Whether they were read for something else than `key`: they are read again.
    pub(super) fn stale(&self, key: &Option<ReadKey>) -> bool {
        &self.read != key
    }

    pub(super) fn set(&mut self, key: Option<ReadKey>, rows: Vec<SessionArtifact>) {
        self.read = key;
        self.rows = rows;
    }
}

impl SidePane {
    /// Whether the session on show made artifacts: the Artifacts tab offers its This session filter.
    pub(super) fn lists_artifacts(&self) -> bool {
        !self.made().is_empty()
    }

    /// The session's artifacts, as read last: pages newest first, then media.
    pub(super) fn made(&self) -> &[SessionArtifact] {
        self.artifact_list.as_ref().map_or(&[], |read| read.rows.as_slice())
    }
}

/// A line of the Library page under This session.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Line<'a> {
    /// The Library's row for one of the session's pages.
    Row(&'a Row),
    /// One of the session's pages the lists do not hold, or an image or a video it saved.
    Made(&'a SessionArtifact),
}

/// Whether `row` is a share or a draft of a page in `pages`.
fn of_pages(row: &Row, pages: &[&str]) -> bool {
    let named = |id: &Option<String>| id.as_deref().is_some_and(|id| pages.contains(&id));
    named(&row.source_page)
        || named(&row.owned_page)
        || matches!(&row.open, Open::Page(id) if pages.contains(&id.as_str()))
}

/// Whether any list holds page `id`.
fn listed(lists: &Lists, id: &str) -> bool {
    lists
        .all
        .iter()
        .chain(&lists.with)
        .chain(&lists.by)
        .chain(&lists.pages)
        .any(|row| of_pages(row, &[id]))
}

/// What This session shows on `tab` for `kind` and `query`: the Library's rows for the session's pages (`lists`,
/// while they are read), then, on All and My drafts, its pages the lists do not hold yet and its images and videos.
pub(super) fn session_lines<'a>(
    lists: Option<&'a Lists>,
    made: &'a [SessionArtifact],
    tab: Tab,
    kind: Kind,
    query: &str,
) -> Vec<Line<'a>> {
    let pages: Vec<&str> = made
        .iter()
        .filter_map(|artifact| match artifact {
            SessionArtifact::Page { id, .. } => Some(id.as_str()),
            SessionArtifact::Media { .. } => None,
        })
        .collect();
    let mut lines: Vec<Line<'a>> = lists
        .map(|lists| {
            lists
                .visible(tab, kind, query)
                .into_iter()
                .filter(|row| of_pages(row, &pages))
                .map(Line::Row)
                .collect()
        })
        .unwrap_or_default();
    if !matches!(tab, Tab::All | Tab::Pages) {
        return lines;
    }
    let query = query.trim().to_lowercase();
    let found = |text: &str| query.is_empty() || text.to_lowercase().contains(&query);
    for artifact in made {
        let shown = match artifact {
            SessionArtifact::Page { id, title, format, .. } => {
                !lists.is_some_and(|lists| listed(lists, id))
                    && (kind == Kind::All || Kind::of_format(format.as_deref()) == kind)
                    && found(title)
            }
            SessionArtifact::Media { .. } => kind == Kind::All && found(&artifact.label()),
        };
        if shown {
            lines.push(Line::Made(artifact));
        }
    }
    lines
}

/// A tab's count under This session.
pub(super) fn session_count(lists: Option<&Lists>, made: &[SessionArtifact], tab: Tab, kind: Kind) -> String {
    session_lines(lists, made, tab, kind, "").len().to_string()
}

/// The second line of a page the lists do not hold, or of an image or a video: its kind, then where it is from.
pub(super) fn made_line(artifact: &SessionArtifact) -> String {
    format!("{} · in this session", artifact.note())
}

/// A session line's ⋯: Open first, then what applies to it. Read as the menu opens.
pub(super) fn row_menu(
    mut menu: PopupMenu,
    row: &SessionArtifact,
    workspace: &Entity<Workspace>,
    cx: &App,
) -> PopupMenu {
    let weak = workspace.downgrade();
    let open = row.clone();
    menu = menu.item(
        PopupMenuItem::new("Open")
            .icon(Icon::new(Lucide::PanelRightOpen))
            .on_click(move |_, window, cx| {
                if let Some(workspace) = weak.upgrade() {
                    workspace.update(cx, |this, cx| this.open_session_artifact(&open, window, cx));
                }
            }),
    );
    match row {
        SessionArtifact::Page { id, .. } => page_menu(menu, id, workspace, cx),
        SessionArtifact::Media { path } => media_menu(menu, path, workspace.read(cx)),
    }
}

/// A page's: Share…, then its card's More actions (`page_card_menu.rs`). Before the Library has read the page, Open in
/// browser only; Share reads the lists, then opens the sheet.
fn page_menu(mut menu: PopupMenu, id: &str, workspace: &Entity<Workspace>, cx: &App) -> PopupMenu {
    let this = workspace.read(cx);
    let weak = workspace.downgrade();
    let share = id.to_string();
    menu = menu.item(
        PopupMenuItem::new(Action::Share.label())
            .icon(Icon::new(Action::Share.icon()))
            .disabled(this.card_share(id, cx) == CardShare::NotYours)
            .on_click(move |_, window, cx| {
                if let Some(workspace) = weak.upgrade() {
                    workspace.update(cx, |this, cx| this.share_card_page(&share, window, cx));
                }
            }),
    );
    let actions = match this.card_item(id) {
        Some(item) => card_actions(&item, this.org_admin(cx)),
        None => vec![Action::Browser],
    };
    let mut group = None;
    for action in actions {
        if group != Some(action.group()) {
            menu = menu.separator();
        }
        group = Some(action.group());
        let weak = workspace.downgrade();
        let page = id.to_string();
        menu = menu.item(
            PopupMenuItem::new(action.label())
                .icon(Icon::new(action.icon()))
                .on_click(move |_, window, cx| {
                    if let Some(workspace) = weak.upgrade() {
                        workspace.update(cx, |this, cx| this.card_action(action, &page, window, cx));
                    }
                }),
        );
    }
    menu
}

/// An image's or a video's: Open with default app and Download…, when its file is on this computer.
fn media_menu(menu: PopupMenu, path: &str, workspace: &Workspace) -> PopupMenu {
    let Some(file) = workspace.media_file(path) else {
        return menu;
    };
    let name = crate::code_media::file_name(path);
    let open = file.clone();
    menu.separator()
        .item(
            PopupMenuItem::new("Open with default app")
                .icon(Icon::new(Lucide::ExternalLink))
                .on_click(move |_, _, cx| cx.open_with_system(&open)),
        )
        .item(
            PopupMenuItem::new("Download…")
                .icon(Icon::new(Lucide::Download))
                .on_click(move |_, _, cx| super::artifact_media::download(name.clone(), None, Some(file.clone()), cx)),
        )
}

#[cfg(test)]
#[path = "artifact_list_tests.rs"]
mod tests;
