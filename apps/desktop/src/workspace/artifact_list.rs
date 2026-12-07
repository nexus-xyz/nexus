//! The Artifacts tab with no artifact open: every artifact the session made, to open one. Before, the tab showed only
//! while an artifact was open, and another one could be reached only from its card in the transcript or the header's
//! switcher, so a session whose page was closed had no way back to it from the Workbench.
//!
//! The list holds the rows the header's switcher lists (`artifact_switcher.rs`): the session's pages, newest first,
//! then the images and videos it saved, each kind under its heading. A field above them filters by title and kind.
//! ↑ and ↓ move, ↵ opens, / goes to the filter and Esc clears it; a footer says so. Each row's ⋯ shows under the
//! pointer (and on the row the keys are on), with the row's actions:
//! a page's Open, Share… and the Library's actions, as its card's More menu (`page_card_menu.rs`); an image's or a
//! video's Open, Open with default app and Download…, as the open media's ⋯ (`artifact_media.rs`).
//!
//! An open artifact's header leads with ‹, back to this list (`page_header.rs`). The list is read again only when the
//! scope or its transcript changes, not as it draws: listing walks the session's blocks.
//!
//! A session or chat that made nothing yet has no Artifacts tab, but the Workbench's overview, its "+" and the tab's
//! key still offer it. Opened, the tab stays on an empty state that says what it will list, with a way to every
//! artifact, until the first one replaces it with the list or the person leaves the tab.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::artifact_switcher::SessionArtifact;
use super::page_card::CardShare;
use super::page_card_menu::card_actions;
use super::side_pane::SidePane;
use super::{View, Workspace, picker_navigation};
use crate::code::Block;
use crate::library::Action;
use crate::palette::Palette;

/// A row's height, and a group's heading's: `uniform_list` measures one item for all of them.
const ROW: f32 = 40.;

/// What the list was read for: the scope's key, its transcript's length and the last block's, so an answer that
/// grows names its media as it streams.
type ReadKey = (String, usize, usize);

/// The row indexes of `rows` that `query` matches, in order: by title or kind, any case. All of them for no query.
pub(super) fn matching(rows: &[SessionArtifact], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    rows.iter()
        .enumerate()
        .filter(|(_, row)| {
            query.is_empty()
                || row.label().to_lowercase().contains(&query)
                || row.note().to_lowercase().contains(&query)
        })
        .map(|(index, _)| index)
        .collect()
}

/// What the list draws, top to bottom: each kind's heading, then its rows.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Item {
    /// "Pages · 3", or "Pages · 1 of 3" while filtering.
    Heading(String),
    /// A row, by its index into the filter's matches (the keys' cursor).
    Row(usize),
}

/// The headings and rows for `shown` (indexes into `rows`, in order: pages, then media). A kind the filter leaves
/// nothing of has no heading.
pub(super) fn items(rows: &[SessionArtifact], shown: &[usize], filtering: bool) -> Vec<Item> {
    let media = |row: &SessionArtifact| matches!(row, SessionArtifact::Media { .. });
    let mut items = Vec::new();
    for (name, is_media) in [("Pages", false), ("Images and videos", true)] {
        let all = rows.iter().filter(|row| media(row) == is_media).count();
        let found: Vec<usize> = shown
            .iter()
            .enumerate()
            .filter(|(_, index)| media(&rows[**index]) == is_media)
            .map(|(at, _)| at)
            .collect();
        if found.is_empty() {
            continue;
        }
        items.push(Item::Heading(if filtering {
            format!("{name} · {} of {all}", found.len())
        } else {
            format!("{name} · {all}")
        }));
        items.extend(found.into_iter().map(Item::Row));
    }
    items
}

pub(super) enum ListEvent {
    /// The person opened a row.
    Open(SessionArtifact),
}

/// The list's model and view.
pub(super) struct ArtifactList {
    rows: Vec<SessionArtifact>,
    /// The rows the filter matches, by index into `rows`.
    shown: Vec<usize>,
    /// What the list draws: `shown` under their kinds' headings.
    items: Vec<Item>,
    query: String,
    /// The row the keys are on, by index into `shown`.
    cursor: usize,
    filter: Entity<InputState>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    /// For the rows' menus, whose actions are the Workspace's.
    workspace: WeakEntity<Workspace>,
    _filter: Subscription,
}

impl EventEmitter<ListEvent> for ArtifactList {}

impl Focusable for ArtifactList {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ArtifactList {
    pub(super) fn new(workspace: WeakEntity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter this session's artifacts"));
        let subscription = cx.subscribe_in(&filter, window, |this, state, event: &InputEvent, _, cx| match event {
            InputEvent::Change => {
                let value = state.read(cx).value().to_string();
                if picker_navigation::query_changed(&mut this.query, &value) {
                    this.refilter();
                    this.cursor = 0;
                    this.scroll.scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                }
            }
            InputEvent::PressEnter { .. } => this.open_cursor(cx),
            _ => {}
        });
        ArtifactList {
            rows: Vec::new(),
            shown: Vec::new(),
            items: Vec::new(),
            query: String::new(),
            cursor: 0,
            filter,
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            workspace,
            _filter: subscription,
        }
    }

    /// Another read of the session's artifacts. `fresh`: of another scope, so the filter starts over; else the keys
    /// stay on the same row.
    pub(super) fn set_rows(
        &mut self,
        rows: Vec<SessionArtifact>,
        fresh: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if fresh && !self.query.is_empty() {
            self.query.clear();
            self.filter.update(cx, |state, cx| state.set_value("", window, cx));
        }
        let keys = |rows: &[SessionArtifact], shown: &[usize]| -> Vec<String> {
            shown.iter().map(|index| rows[*index].key().to_string()).collect()
        };
        let old = keys(&self.rows, &self.shown);
        self.rows = rows;
        self.refilter();
        self.cursor = if fresh {
            0
        } else {
            picker_navigation::reconcile(self.cursor, &old, &keys(&self.rows, &self.shown))
        };
        cx.notify();
    }

    /// The filter's matches and the items drawn for them, after the rows or the query changed.
    fn refilter(&mut self) {
        self.shown = matching(&self.rows, &self.query);
        self.items = items(&self.rows, &self.shown, !self.query.trim().is_empty());
    }

    /// Scroll to the row the keys are on.
    fn reveal(&self, strategy: ScrollStrategy) {
        if let Some(at) = self.items.iter().position(|item| *item == Item::Row(self.cursor)) {
            self.scroll.scroll_to_item(at, strategy);
        }
    }

    /// Put the keys on the row of `key` (a page's id or a file's path), as the person comes back from it.
    pub(super) fn select(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(at) = self.shown.iter().position(|index| self.rows[*index].key() == key) {
            self.cursor = at;
            self.reveal(ScrollStrategy::Center);
            cx.notify();
        }
    }

    /// The row the keys are on.
    #[cfg(test)]
    pub(super) fn cursor_key(&self) -> Option<&str> {
        self.shown.get(self.cursor).map(|index| self.rows[*index].key())
    }

    /// The rows the filter leaves, by key.
    #[cfg(test)]
    pub(super) fn shown_keys(&self) -> Vec<&str> {
        self.shown.iter().map(|index| self.rows[*index].key()).collect()
    }

    fn open(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(row) = self.shown.get(at).map(|index| self.rows[*index].clone()) else {
            return;
        };
        self.cursor = at;
        cx.emit(ListEvent::Open(row));
    }

    fn open_cursor(&mut self, cx: &mut Context<Self>) {
        self.open(self.cursor, cx);
    }

    /// ↑, ↓, ↵, / and Esc, before the filter sees them.
    fn keys(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let mods = event.keystroke.modifiers;
        if mods.alt || mods.shift || mods.control || mods.platform {
            return;
        }
        let typing = self.filter.read(cx).focus_handle(cx).is_focused(window);
        match event.keystroke.key.as_str() {
            "up" | "down" => {
                self.cursor = picker_navigation::step(self.cursor, self.shown.len(), event.keystroke.key == "down");
                self.reveal(ScrollStrategy::Nearest);
                cx.notify();
            }
            "enter" if !typing => self.open_cursor(cx),
            "/" if !typing => self.filter.update(cx, |state, cx| state.focus(window, cx)),
            "escape" if !self.query.is_empty() => {
                picker_navigation::clear_search(&mut self.query, &self.filter, window, cx);
                self.refilter();
                self.cursor = 0;
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn render_row(&self, at: usize, row: &SessionArtifact, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let group: SharedString = format!("artifact-row-{at}").into();
        let current = at == self.cursor;
        let workspace = self.workspace.clone();
        let menu_row = row.clone();
        let title: SharedString = format!("{} actions", row.label()).into();
        h_flex()
            .id(("artifact-row", at))
            .debug_selector(move || format!("artifact-row-{at}"))
            .group(group.clone())
            .w_full()
            .h(px(ROW))
            .pl(px(8.))
            .pr(px(4.))
            .gap(px(10.))
            .rounded(px(crate::tokens::radius::CONTROL))
            .text_size(px(13.))
            .text_color(palette.foreground)
            .cursor_pointer()
            .when(current, |row| row.bg(palette.selected))
            .when(!current, |row| row.hover(|style| style.bg(palette.hover)))
            .on_click(cx.listener(move |this, _, _, cx| this.open(at, cx)))
            .child(
                div()
                    .flex_none()
                    .size(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(crate::tokens::radius::INLINE))
                    .bg(palette.hover)
                    .child(Icon::new(row.icon()).size(px(14.)).text_color(palette.icon)),
            )
            .child(div().flex_1().min_w(px(0.)).truncate().child(row.label()))
            .child(
                div()
                    .flex_none()
                    .text_size(px(12.))
                    .text_color(if current { palette.muted } else { palette.faint })
                    .child(row.note()),
            )
            .child(
                // Its own click stops here: the row under it would open the artifact.
                div()
                    .id(("artifact-row-actions", at))
                    .flex_none()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .when(!current, |slot| {
                        slot.invisible().group_hover(group, |style| style.visible())
                    })
                    .child(
                        Button::new(("artifact-row-more", at))
                            .icon(Lucide::Ellipsis)
                            .ghost()
                            .w(px(28.))
                            .h(px(28.))
                            .accessibility_label(title.clone())
                            .tooltip(title)
                            .debug_selector(move || format!("artifact-row-more-{at}"))
                            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                                let Some(workspace) = workspace.upgrade() else {
                                    return menu;
                                };
                                row_menu(menu, &menu_row, &workspace, cx)
                            }),
                    ),
            )
            .into_any_element()
    }
}

/// A kind's heading, as tall as a row and set on its floor, so the rows keep one height.
fn render_heading(label: String, palette: Palette) -> AnyElement {
    div()
        .w_full()
        .h(px(ROW))
        .flex()
        .items_end()
        .px(px(8.))
        .pb(px(6.))
        .text_size(px(11.))
        .text_color(palette.faint)
        .child(label)
        .into_any_element()
}

/// A key and what it does, for the footer.
fn render_key(key: &'static str, does: &'static str, palette: Palette) -> Div {
    h_flex()
        .gap(px(6.))
        .child(
            div()
                .px(px(6.))
                .py(px(1.))
                .rounded(px(crate::tokens::radius::INLINE))
                .border_1()
                .border_color(palette.border)
                .child(key),
        )
        .child(does)
}

impl Render for ArtifactList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.global::<crate::pages::Theme>().0;
        let filtering = !self.query.trim().is_empty();
        let body = if self.items.is_empty() {
            div()
                .px(px(8.))
                .py(px(12.))
                .text_size(px(13.))
                .text_color(palette.muted)
                .child(format!("No artifact matches “{}”.", self.query.trim()))
                .into_any_element()
        } else {
            uniform_list(
                "artifact-rows",
                self.items.len(),
                cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                    range
                        .filter_map(|at| this.items.get(at).cloned())
                        .map(|item| match item {
                            Item::Heading(label) => render_heading(label, palette),
                            Item::Row(at) => {
                                let row = this.rows[this.shown[at]].clone();
                                this.render_row(at, &row, palette, cx)
                            }
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.scroll)
            .flex_1()
            .into_any_element()
        };
        let keys = if filtering {
            h_flex()
                .gap(px(16.))
                .child(render_key("↵", "Open", palette))
                .child(render_key("esc", "Clear the filter", palette))
        } else {
            h_flex()
                .gap(px(16.))
                .child(render_key("↑↓", "Move", palette))
                .child(render_key("↵", "Open", palette))
                .child(render_key("/", "Filter", palette))
        };
        v_flex()
            .id("artifact-list")
            .debug_selector(|| "artifact-list".into())
            .key_context("ArtifactList")
            .track_focus(&self.focus)
            .size_full()
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| this.keys(event, window, cx)))
            .child(
                v_flex()
                    .flex_1()
                    .min_h(px(0.))
                    .px(px(crate::side::INSET - 4.))
                    .pt(px(12.))
                    .child(
                        h_flex()
                            .h(px(32.))
                            .flex_none()
                            .mx(px(4.))
                            .mb(px(4.))
                            .px(px(10.))
                            .gap(px(8.))
                            .rounded(px(crate::tokens::radius::CONTROL))
                            .bg(palette.hover)
                            .border_1()
                            .border_color(palette.border)
                            .text_size(px(13.))
                            .child(Icon::new(Lucide::Search).size(px(14.)).text_color(palette.faint))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .child(Input::new(&self.filter).appearance(false)),
                            ),
                    )
                    .child(body),
            )
            .child(
                keys.flex_none()
                    .px(px(crate::side::INSET))
                    .py(px(8.))
                    .border_t_1()
                    .border_color(palette.border)
                    .text_size(px(12.))
                    .text_color(palette.faint),
            )
    }
}

/// What the list is read for, in scope `scope` (`Scope::artifact_key`) showing `view`, whose chat has `chat_entries`:
/// None outside a chat or a Code session.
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

/// The list in the Workbench, and what it was last read for.
pub(super) struct ListSlot {
    list: Entity<ArtifactList>,
    read: Option<ReadKey>,
    has_rows: bool,
    _events: Subscription,
}

impl ListSlot {
    /// A list whose rows open in the Workspace's Artifacts tab.
    pub(super) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let workspace = cx.entity().downgrade();
        let list = cx.new(|cx| ArtifactList::new(workspace, window, cx));
        let events = cx.subscribe_in(&list, window, |this, _, event: &ListEvent, window, cx| match event {
            ListEvent::Open(artifact) => this.open_session_artifact(artifact, window, cx),
        });
        ListSlot {
            list,
            read: None,
            has_rows: false,
            _events: events,
        }
    }

    /// Whether the list was read for something else than `key`: its rows are read again.
    pub(super) fn stale(&self, key: &Option<ReadKey>) -> bool {
        &self.read != key
    }

    /// `rows`, read for `key`. Another scope's start with no filter.
    pub(super) fn read(&mut self, key: Option<ReadKey>, rows: Vec<SessionArtifact>, window: &mut Window, cx: &mut App) {
        let fresh = self.read.as_ref().map(|read| &read.0) != key.as_ref().map(|key| &key.0);
        self.read = key;
        self.has_rows = !rows.is_empty();
        self.list.update(cx, |list, cx| list.set_rows(rows, fresh, window, cx));
    }

    /// The list, while it has rows.
    pub(super) fn element(&self) -> Option<AnyElement> {
        self.has_rows.then(|| self.list.clone().into_any_element())
    }

    /// Show the list again, the keys on the row of `key` (the artifact the person comes back from), and give it the
    /// keys.
    pub(super) fn back_to(&self, key: Option<&str>, window: &mut Window, cx: &mut App) {
        self.list.update(cx, |list, cx| {
            if let Some(key) = key {
                list.select(key, cx);
            }
        });
        self.list.focus_handle(cx).focus(window, cx);
    }
}

impl SidePane {
    /// Whether the Artifacts tab has a list to show while no artifact is open.
    pub(super) fn lists_artifacts(&self) -> bool {
        self.artifact_list.as_ref().is_some_and(|slot| slot.has_rows)
    }
}

/// A row's ⋯: Open first, then what applies to it. Read as the menu opens.
fn row_menu(mut menu: PopupMenu, row: &SessionArtifact, workspace: &Entity<Workspace>, cx: &App) -> PopupMenu {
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
