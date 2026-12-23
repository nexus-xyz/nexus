//! Search (Ctrl or Cmd + K, or the head's button), as Desktop's palette: the latest sessions and a few actions first,
//! then what matches the words, here and in all that Nexus has. Enter or a press opens a row.

use std::time::Duration;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Enter, Escape, Input, InputEvent, InputState, MoveDown, MoveUp};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable as _, KeyBinding, MouseButton,
    MouseDownEvent, OperatingSystem, ScrollHandle, SharedString, Subscription, Task, Window, actions, div, px,
    relative,
};
use nexus_client_core::search::SearchHit;
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::menu::menu_box;
use nexus_desktop_ui::motion;
use nexus_desktop_ui::palette::Palette;
use nexus_view_models::find::score;
use nexus_view_models::millis;

use crate::app::{NexusWeb, Phase, narrow};
use crate::gateway::Failure;

actions!(search, [OpenSearch]);

/// Nexus is asked once the typing pauses this long, as on Desktop.
const DEBOUNCE: Duration = Duration::from_millis(120);
/// Rows per group, as on Desktop.
const PER_GROUP: usize = 6;
/// The dialog's width and its place under the window's top, as Desktop's. A small window has less of both.
const WIDTH: f32 = 640.;
const TOP: f32 = 96.;
const MARGIN: f32 = 12.;

/// Cmd + K on a Mac, whose Ctrl + K cuts the rest of a line. Ctrl + K elsewhere.
pub fn bind_keys(cx: &mut App) {
    let key = match cx.platform_info().os {
        OperatingSystem::Mac | OperatingSystem::Ios => "cmd-k",
        _ => "ctrl-k",
    };
    cx.bind_keys([KeyBinding::new(key, OpenSearch, None)]);
}

/// Where a row leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum To {
    /// A chat or a Code session, by its id.
    Session(String),
    /// A new chat, or a new Code session in this project.
    New(Option<String>),
    Sidebar,
    /// A page of nexus.inc, in a new tab.
    Page(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    group: SharedString,
    icon: Lucide,
    title: SharedString,
    sub: Option<SharedString>,
    to: To,
}

/// What the page itself knows: its sessions, newest first, and its actions.
#[derive(Debug, Clone, Default)]
pub struct Known {
    pub sessions: Vec<Row>,
    pub actions: Vec<Row>,
}

/// What the dialog tells its owner.
#[derive(Debug, Clone, PartialEq)]
pub enum Told {
    /// The person paused on these words: ask Nexus.
    Ask(String),
    Go(To),
    Closed,
}

/// The dialog while it is open.
pub struct Open {
    pub(crate) search: Entity<Search>,
    /// What had the focus.
    before: Option<FocusHandle>,
    _told: Subscription,
}

pub struct Search {
    input: Entity<InputState>,
    known: Known,
    /// What Nexus found, and for which words.
    found: Option<(String, Result<Vec<SearchHit>, ()>)>,
    rows: Vec<Row>,
    cursor: usize,
    scroll: ScrollHandle,
    pause: Option<Task<()>>,
    _typed: Subscription,
}

impl EventEmitter<Told> for Search {}

/// The rows for `query`, group by group: each group in the order of its best row.
fn rows(known: &Known, query: &str, hits: &[SearchHit]) -> Vec<Row> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        let latest = known.sessions.iter().take(PER_GROUP);
        return latest.chain(&known.actions).cloned().collect();
    }
    let ranked = |rows: &[Row]| {
        let mut found: Vec<(f32, Row)> = rows
            .iter()
            .filter_map(|row| Some((score(&row.title, &query)?, row.clone())))
            .collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        found.truncate(PER_GROUP);
        let best = found.first().map_or(0., |(best, _)| *best);
        (best, found.into_iter().map(|(_, row)| row).collect::<Vec<Row>>())
    };
    let (best, mut sessions) = ranked(&known.sessions);
    let mut others: Vec<(f32, Vec<Row>)> = Vec::new();
    for hit in hits {
        let row = hit_row(hit);
        let there = |rows: &[Row]| rows.iter().any(|one| one.to == row.to);
        if hit.entity == "session" {
            if sessions.len() < PER_GROUP && !there(&sessions) {
                sessions.push(row);
            }
        } else if let Some((_, group)) = others.iter_mut().find(|(_, rows)| rows[0].group == row.group) {
            if group.len() < PER_GROUP {
                group.push(row);
            }
        } else {
            others.push((0.55, vec![row]));
        }
    }
    // Desktop's order: what Nexus found in a chat counts as a fair match, and the rest comes after it.
    let mut groups = vec![(best.max(0.6), sessions), ranked(&known.actions)];
    groups.extend(others);
    groups.retain(|(_, rows)| !rows.is_empty());
    groups.sort_by(|a, b| b.0.total_cmp(&a.0));
    groups.into_iter().flat_map(|(_, rows)| rows).collect()
}

fn hit_row(hit: &SearchHit) -> Row {
    let session = hit.entity == "session";
    Row {
        group: if session {
            tr("Sessions")
        } else {
            hit.group.clone().into()
        },
        icon: match hit.entity.as_str() {
            "session" => Lucide::MessageSquare,
            "artifact" => Lucide::Share2,
            "member" | "invitation" => Lucide::Users,
            "team" => Lucide::UsersRound,
            "model" | "policy" => Lucide::Cpu,
            _ => Lucide::ArrowUpRight,
        },
        title: hit.title.clone().into(),
        sub: hit.subtitle.clone().map(Into::into),
        to: if session {
            To::Session(hit.id.clone())
        } else {
            To::Page(hit.url.clone())
        },
    }
}

impl Search {
    fn new(known: Known, window: &mut Window, cx: &mut Context<Self>) -> Search {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search sessions, people and pages")));
        let typed = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if let InputEvent::Change = event {
                this.typed(cx);
            }
        });
        input.focus_handle(cx).focus(window, cx);
        let rows = rows(&known, "", &[]);
        Search {
            input,
            known,
            found: None,
            rows,
            cursor: 0,
            scroll: ScrollHandle::new(),
            pause: None,
            _typed: typed,
        }
    }

    fn query(&self, cx: &App) -> String {
        self.input.read(cx).value().trim().to_owned()
    }

    fn typed(&mut self, cx: &mut Context<Self>) {
        let query = self.query(cx);
        self.cursor = 0;
        self.scroll.scroll_to_item(0);
        self.pause = (!query.is_empty()).then(|| {
            let query = query.clone();
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(DEBOUNCE).await;
                this.update(cx, |_, cx| cx.emit(Told::Ask(query))).ok();
            })
        });
        // What Nexus found for the words before stays until it answers these: the rows do not blink.
        if query.is_empty() {
            self.found = None;
        }
        self.arrange(cx);
    }

    fn arrange(&mut self, cx: &mut Context<Self>) {
        let hits = match &self.found {
            Some((_, Ok(hits))) => hits.as_slice(),
            _ => &[],
        };
        let rows = rows(&self.known, &self.query(cx), hits);
        // The row that the person is on stays theirs when an answer adds rows over it.
        let on = self.rows.get(self.cursor).filter(|_| self.cursor > 0);
        self.cursor = on
            .and_then(|on| rows.iter().position(|row| row.to == on.to))
            .unwrap_or(0);
        self.rows = rows;
        cx.notify();
    }

    /// Nexus answered for `query`. An answer for words that the person changed since is late.
    pub(crate) fn answer(&mut self, query: String, hits: Result<Vec<SearchHit>, Failure>, cx: &mut Context<Self>) {
        if query != self.query(cx) {
            return;
        }
        let hits = hits.map_err(|failure| log::warn!("search: {failure}"));
        self.found = Some((query, hits));
        self.arrange(cx);
    }

    fn searching(&self, query: &str) -> bool {
        !query.is_empty() && self.found.as_ref().is_none_or(|(answered, _)| answered != query)
    }

    fn step(&mut self, down: bool, cx: &mut Context<Self>) {
        let count = self.rows.len();
        if count > 0 {
            self.cursor = (self.cursor + if down { 1 } else { count - 1 }) % count;
            self.scroll.scroll_to_item(self.child_of(self.cursor));
            cx.notify();
        }
    }

    /// The place of row `at` among the list's children, which hold each group's name too.
    fn child_of(&self, at: usize) -> usize {
        at + (0..=at).filter(|at| self.starts_group(*at)).count()
    }

    fn starts_group(&self, at: usize) -> bool {
        at == 0 || self.rows[at - 1].group != self.rows[at].group
    }

    fn render_row(&self, at: usize, row: &Row, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let on = at == self.cursor;
        let to = row.to.clone();
        let ink = if on { palette.foreground } else { palette.icon };
        h_flex()
            .id(("search-row", at))
            .debug_selector(move || format!("search-row-{at}"))
            .flex_none()
            .min_h(px(36.))
            .px(px(10.))
            .py(px(6.))
            .gap(px(12.))
            .rounded(px(6.))
            .text_size(px(13.))
            .cursor_pointer()
            .when(on, |item| item.bg(palette.menu_hover))
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                if this.cursor != at {
                    this.cursor = at;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(Told::Go(to.clone()))))
            .child(Icon::new(row.icon).size(px(16.)).text_color(ink))
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(0.))
                    .gap(px(8.))
                    .items_baseline()
                    .child(
                        div()
                            .flex_none()
                            .max_w(relative(0.7))
                            .truncate()
                            .child(row.title.clone()),
                    )
                    .children(row.sub.clone().map(|sub| {
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .text_size(px(12.))
                            .text_color(palette.faint)
                            .child(sub)
                    })),
            )
            .when(matches!(row.to, To::Page(_)), |item| {
                item.child(Icon::new(Lucide::ArrowUpRight).size(px(14.)).text_color(palette.faint))
            })
    }
}

impl Render for Search {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::shell::palette(window, cx);
        let size = window.viewport_size();
        let (whole, height) = (f32::from(size.width), f32::from(size.height));
        let top = TOP.min(height * 0.12).max(MARGIN);
        let query = self.query(cx);
        let searching = self.searching(&query);
        let failed = matches!(&self.found, Some((_, Err(())))) && !searching;
        let mut list = v_flex()
            .id("search-list")
            .flex_1()
            .min_h(px(0.))
            .max_h(px(520_f32.min(height - top - MARGIN - 60.)))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(8.))
            .pb(px(8.));
        for (at, row) in self.rows.iter().enumerate() {
            if self.starts_group(at) {
                list = list.child(
                    div()
                        .flex_none()
                        .pt(px(12.))
                        .px(px(10.))
                        .pb(px(4.))
                        .text_size(px(12.))
                        .text_color(palette.faint)
                        .child(row.group.clone()),
                );
            }
            list = list.child(self.render_row(at, row, palette, cx));
        }
        let says = |text: SharedString| {
            let line = div().px(px(18.)).py(px(12.)).text_size(px(13.));
            line.text_color(palette.muted).child(text)
        };
        let nothing = self.rows.is_empty().then(|| match searching {
            true => says(tr("Searching…")),
            false => says(format!("Nothing matches “{query}”.").into()),
        });
        let dialog = menu_box("search", WIDTH.min(whole - 2. * MARGIN), palette)
            .debug_selector(|| "search".into())
            .p(px(0.))
            .max_h(px(height - top - MARGIN))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                this.step(false, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                this.step(true, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|_, _: &Escape, _, cx| {
                cx.emit(Told::Closed);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &Enter, _, cx| {
                if let Some(row) = this.rows.get(this.cursor) {
                    cx.emit(Told::Go(row.to.clone()));
                }
                cx.stop_propagation();
            }))
            .child(
                h_flex()
                    .flex_none()
                    .h(px(52.))
                    .px(px(18.))
                    // The field has room of its own on its left.
                    .gap(px(2.))
                    .child(Icon::new(Lucide::Search).size(px(16.)).text_color(palette.icon))
                    .child(div().flex_1().child(Input::new(&self.input).appearance(false))),
            )
            .child(list)
            .children(nothing)
            .when(failed, |dialog| {
                dialog.child(says(tr("Search is unavailable. This is what the page already has.")))
            });
        div()
            .id("search-veil")
            .absolute()
            .inset_0()
            .occlude()
            .bg(palette.scrim)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _, cx| cx.emit(Told::Closed)),
            )
            .child(
                h_flex()
                    .w_full()
                    .justify_center()
                    .items_start()
                    .pt(px(top))
                    .child(motion::arrive(div().child(dialog), "search-in", -6.)),
            )
    }
}

impl NexusWeb {
    /// The key opens the search from anywhere in the page, also when nothing has the focus.
    pub(crate) fn follow_search_key(window: &Window, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        let handle = window.window_handle();
        App::on_action(cx, move |_: &OpenSearch, cx: &mut App| {
            let view = view.clone();
            // The window is busy with the key itself.
            cx.defer(move |cx| {
                handle
                    .update(cx, |_, window, cx| {
                        view.update(cx, |this, cx| this.toggle_search(window, cx))
                    })
                    .ok();
            });
        });
    }

    /// A press on the head's button. One with the pointer takes the focus from the message or from Settings, so it goes
    /// back there first.
    pub(crate) fn press_search(&mut self, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !event.is_keyboard() {
            if let Some(keys) = self.settings_keys() {
                keys.focus(window, cx);
            } else if self.takes_caret(window) {
                self.composer.update(cx, |composer, cx| composer.focus(window, cx));
            }
        }
        self.toggle_search(window, cx);
    }

    pub(crate) fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.is_some() {
            return self.close_search(true, window, cx);
        }
        if *self.phase() != Phase::Ready {
            return;
        }
        // A menu that closes takes its own focus with it.
        let closed = self.shell.close_menus();
        let before = window.focused(cx).filter(|_| !closed);
        let known = self.known(cx);
        let search = cx.new(|cx| Search::new(known, window, cx));
        let told = cx.subscribe_in(&search, window, |this, _, told: &Told, window, cx| match told {
            Told::Ask(query) => this.ask_search(query.clone(), cx),
            Told::Closed => this.close_search(true, window, cx),
            Told::Go(to) => {
                this.close_search(false, window, cx);
                this.go_to(to.clone(), window, cx);
            }
        });
        self.search = Some(Open {
            search,
            before,
            _told: told,
        });
        cx.notify();
    }

    /// Whether the caret may go to the message. On a phone it would raise the keyboard over the chat, and Channels and
    /// Settings have no message field of a chat.
    fn takes_caret(&self, window: &Window) -> bool {
        !narrow(window) && !self.covered()
    }

    /// `back`: the focus returns to where it was. Else it goes to Settings or the message.
    fn close_search(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.search.take().and_then(|open| open.before).filter(|_| back);
        if let Some(before) = before {
            before.focus(window, cx);
        } else if let Some(keys) = self.settings_keys() {
            keys.focus(window, cx);
        } else if self.takes_caret(window) {
            self.composer.update(cx, |composer, cx| composer.focus(window, cx));
        } else {
            window.blur(cx);
        }
        cx.notify();
    }

    /// What the page can find with no server: the sessions in its list, and what a person can do here.
    fn known(&self, cx: &App) -> Known {
        let cloud = self.cloud.read(cx);
        let projects = cloud.projects(cx);
        let row = |group: &'static str, icon, title: SharedString, to| Row {
            group: tr(group),
            icon,
            title,
            sub: None,
            to,
        };
        let mut sessions: Vec<_> = cloud.rows().iter().filter(|row| !row.archived).collect();
        sessions.sort_by_key(|row| std::cmp::Reverse(millis(row.acted_at.as_ref().unwrap_or(&row.created_at))));
        let sessions = sessions
            .into_iter()
            .map(|one| {
                let project = one.project.as_ref();
                let project = project.and_then(|id| projects.iter().find(|project| project.id == *id));
                let icon = match project {
                    Some(_) => Lucide::Folder,
                    None => Lucide::MessageSquare,
                };
                let title = named(&one.title);
                let mut found = row("Sessions", icon, title, To::Session(one.id.clone()));
                found.sub = project.map(|project| project.name.clone().into());
                found
            })
            .collect();
        let mut actions = vec![
            row("Actions", Lucide::SquarePen, tr("New session"), To::New(None)),
            row("Actions", Lucide::PanelLeft, tr("Toggle sidebar"), To::Sidebar),
        ];
        if self.starts_code(cx) {
            actions.extend(projects.iter().map(|project| {
                let title = format!("New session in {}", project.name);
                row(
                    "Actions",
                    Lucide::Folder,
                    title.into(),
                    To::New(Some(project.id.clone())),
                )
            }));
        }
        Known { sessions, actions }
    }

    fn ask_search(&mut self, _query: String, cx: &mut Context<Self>) {
        // The sample chats have no server.
        let Some(_token) = self.session().map(|session| session.token.clone()) else {
            return self.answer_search(_query, Ok(Vec::new()), cx);
        };
        #[cfg(target_family = "wasm")]
        cx.spawn(async move |this, cx| {
            let hits = crate::gateway::search(&_token, &_query).await;
            this.update(cx, |this, cx| this.answer_search(_query, hits, cx)).ok();
        })
        .detach();
    }

    pub(crate) fn answer_search(
        &mut self,
        query: String,
        hits: Result<Vec<SearchHit>, Failure>,
        cx: &mut Context<Self>,
    ) {
        if let Some(open) = &self.search {
            open.search.update(cx, |search, cx| search.answer(query, hits, cx));
        }
    }

    fn go_to(&mut self, to: To, window: &mut Window, cx: &mut Context<Self>) {
        match to {
            To::Session(id) => self.open_chat(id, cx),
            To::New(None) => self.new_chat(window, cx),
            To::New(Some(project)) => self.start_in(project, window, cx),
            To::Sidebar => self.toggle_sidebar(window, cx),
            // Only a page of the server that this page is from.
            To::Page(path) if path.starts_with('/') && !path.starts_with("//") => cx.open_url(&path),
            To::Page(path) => log::warn!("search: not a page here: {path}"),
        }
    }
}

/// A session with no title yet has the words that its row in the sidebar has.
fn named(title: &str) -> SharedString {
    match title.trim() {
        "" => tr("New session"),
        title => title.to_owned().into(),
    }
}
