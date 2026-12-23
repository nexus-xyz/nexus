//! Desktop's window in the browser: its frame, its head and its sidebar, drawn by the crates Desktop draws them with
//! (`nexus_desktop_ui::window_head`, `nexus-desktop-sidebar`). The browser has the person's cloud chats and no local
//! sessions, so the sidebar shows the places and rows the browser can act on: New session, and the chats in the
//! default section, "General" (`chat_list.rs`). What Desktop shows on top of that (Search, Inbox, Artifacts, projects, Code sessions)
//! comes as each view moves to a crate that builds for the browser.

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_new_session::menus::LaunchMenu;
use nexus_desktop_sidebar::edge_cue::{Cue, EdgeCue, Snapshot, Target};
use nexus_desktop_sidebar::filter::SidebarFilter;
use nexus_desktop_sidebar::host::SidebarHost;
use nexus_desktop_sidebar::org_menu::OrgMenu;
use nexus_desktop_sidebar::panel::{self, Panel};
use nexus_desktop_sidebar::rows::{icon_button, menu_row, place_row};
use nexus_desktop_sidebar::session_drop::Place;
use nexus_desktop_sidebar::view::{Sidebar, SidebarEvent};
use nexus_desktop_ui::buttons::{focusable, glyph};
use nexus_desktop_ui::frost::{self, Frost, Look};
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::palette::{Palette, ThemeChoice};
use nexus_desktop_ui::pane_parts::INSET;
use nexus_desktop_ui::status_marks::Marks;
use nexus_desktop_ui::tokens;
use nexus_desktop_ui::tooltip::Tip;
use nexus_desktop_ui::window_head::{self, bar_button, nav_button};

use crate::app::{NexusWeb, narrow};
use crate::chat_list::RowOpen;
use crate::code::{Side, Tab};
use crate::gateway::Session;

/// The browser app as the sidebar's host: what the sidebar's view needs from its window.
struct WebHost(WeakEntity<NexusWeb>);

impl SidebarHost for WebHost {
    fn observe(&self, cx: &mut Context<Sidebar>) -> Option<Subscription> {
        let app = self.0.upgrade()?;
        Some(cx.observe(&app, |_, _, cx| cx.notify()))
    }

    fn render_panel(&self, sidebar: &Sidebar, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let app = self.0.upgrade()?;
        Some(app.update(cx, |app, cx| {
            let palette = palette(window, cx);
            app.render_sidebar_panel(sidebar, palette, window, cx)
        }))
    }

    fn theme(&self, cx: &App) -> Option<ThemeChoice> {
        Some(theme(cx))
    }

    // The browser has no find field yet.
    fn filtering(&self, _: &App) -> bool {
        false
    }

    // Chats do not wait on the person, so there is never a waiting row to point at.
    fn edge_cue(&self, _: &Snapshot, _: &App) -> Option<Cue> {
        None
    }

    fn go_to_waiting(&self, _: &Target, _: &ScrollHandle, _: &mut Window, _: &mut App) {}

    fn unfold(&self, place: &Place, cx: &mut App) {
        let Some(app) = self.0.upgrade() else { return };
        if let Place::Section(id) = place {
            let sidebar = app.read(cx).shell.sidebar.clone();
            sidebar.update(cx, |sidebar, cx| sidebar.fold_section(id, false, cx));
        }
    }
}

/// The theme the person picked, for everything on the page.
struct Worn(ThemeChoice);

impl Global for Worn {}

pub(crate) fn theme(cx: &App) -> ThemeChoice {
    cx.try_global::<Worn>().map(|worn| worn.0).unwrap_or_default()
}

/// Draws the page in `choice` from the next frame.
pub(crate) fn wear_theme(choice: ThemeChoice, cx: &mut App) {
    cx.set_global(Worn(choice));
    #[cfg(target_family = "wasm")]
    crate::browser::tint(choice);
    cx.refresh_windows();
}

/// Desktop's palette, solid: the browser has no Transparency setting and no colour theme yet.
pub fn palette(window: &Window, cx: &App) -> Palette {
    Palette::nexus(is_dark(window, cx))
}

pub fn is_dark(window: &Window, cx: &App) -> bool {
    Palette::is_dark(theme(cx), window.appearance())
}

/// The sidebar's width: Desktop's, or the whole window when it is narrow.
pub fn sidebar_width(window: &Window) -> f32 {
    if narrow(window) {
        f32::from(window.viewport_size().width) - frost::GUTTER
    } else {
        tokens::SIDEBAR
    }
}

/// The width of a session's side pane beside the conversation: Desktop's when it opens, and less where the
/// conversation needs the room. None: they do not fit side by side, and the pane takes the conversation's place.
fn side_width(window: &Window, sidebar: bool) -> Option<f32> {
    let whole = f32::from(window.viewport_size().width);
    let sidebar = if sidebar {
        sidebar_width(window) + frost::GUTTER
    } else {
        0.
    };
    let room = whole - sidebar - CONVERSATION;
    (room >= SIDE_MIN).then(|| room.min((whole * 0.6).floor()).clamp(SIDE_MIN, SIDE))
}

/// Desktop's sizes (`nexus_desktop_core::pane_resize`).
const SIDE: f32 = 440.;
const SIDE_MIN: f32 = 360.;
const CONVERSATION: f32 = 360.;
/// Under this width, only the open tab of the side pane has its name: the head's buttons need the rest.
const SIDE_NAMES: f32 = 500.;

/// What the window holds for its frame: the sidebar's view, and whether it and the person's menu are open.
pub struct Shell {
    pub sidebar: Entity<Sidebar>,
    pub open: bool,
    pub person_menu: bool,
    /// The open account switcher (`accounts.rs`).
    pub(crate) org_menu: Option<OrgMenu>,
    /// The person opened the side pane. It stays open from one Code session to the next.
    pub(crate) side: bool,
    pub(crate) side_tab: Tab,
    /// The tabs the server offers. None: the pane is not offered.
    pub(crate) side_tabs: Vec<Tab>,
    /// The menu or the name field open on a chat's row.
    pub(crate) row: Option<RowOpen>,
    /// The menu open under a new chat's composer (`start.rs`).
    pub(crate) launch: Option<LaunchMenu>,
    marks: Entity<nexus_desktop_ui::status_marks::Overlay>,
    edge_cue: Entity<EdgeCue>,
}

impl Shell {
    pub fn new(window: &mut Window, cx: &mut Context<NexusWeb>) -> (Shell, Subscription) {
        let host: Rc<dyn SidebarHost> = Rc::new(WebHost(cx.weak_entity()));
        let filter = SidebarFilter::default();
        let marks = Marks::new(&filter.scroll, cx);
        let edge_cue = EdgeCue::new(host.clone(), &marks, &filter.scroll, cx);
        let overlay = marks.overlay();
        let sidebar = cx.new(|cx| Sidebar::new(host, filter, marks, edge_cue.clone(), cx));
        let subscription = cx.subscribe_in(&sidebar, window, |app, _, event: &SidebarEvent, window, cx| {
            app.on_sidebar_event(event, window, cx)
        });
        let shell = Shell {
            sidebar,
            open: true,
            person_menu: false,
            org_menu: None,
            side: false,
            side_tab: Tab::Changes,
            side_tabs: Vec::new(),
            row: None,
            launch: None,
            marks: overlay,
            edge_cue,
        };
        (shell, subscription)
    }
}

impl Shell {
    /// The person's tab of the side pane, or the first one the server offers in its place.
    pub(crate) fn offered_tab(&self) -> Option<Tab> {
        let offered = |tab: &&Tab| **tab == self.side_tab;
        self.side_tabs.iter().find(offered).or(self.side_tabs.first()).copied()
    }

    /// A menu or a name field is open: Escape is for it.
    pub(crate) fn has_menu(&self) -> bool {
        self.person_menu || self.org_menu.is_some() || self.row.is_some() || self.launch.is_some()
    }

    /// Closes the open menu or name field. False: none was open.
    pub(crate) fn close_menus(&mut self) -> bool {
        std::mem::take(&mut self.person_menu)
            | self.org_menu.take().is_some()
            | self.row.take().is_some()
            | self.launch.take().is_some()
    }
}

impl NexusWeb {
    fn on_sidebar_event(&mut self, event: &SidebarEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            SidebarEvent::NewSession => self.new_chat(window, cx),
            SidebarEvent::OpenInbox => self.open_inbox(cx),
            SidebarEvent::OpenAssistant => self.open_assistant(cx),
            SidebarEvent::OpenChannels => self.open_channels(cx),
            _ => {}
        }
    }

    /// The window under the page: Desktop's wash, the sidebar's card, the head, and the sidebar beside `main`. A narrow
    /// window with the sidebar open has no `main`.
    pub fn render_frame(
        &self,
        palette: Palette,
        main: Option<AnyElement>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.sidebar_open(window);
        let width = sidebar_width(window);
        let beside = side_width(window, open);
        self.channels
            .sidebar_takes(if open { width + frost::GUTTER } else { 0. });
        let side = main.is_some().then(|| self.side(cx)).flatten().map(|side| {
            div()
                .h_full()
                .map(|pane| match beside {
                    // Its hairline is the divider, which meets the one under the head.
                    Some(width) => pane
                        .flex_none()
                        .w(px(width))
                        .border_l(px(tokens::HAIRLINE))
                        .border_color(palette.border),
                    None => pane.flex_1().min_w(px(0.)),
                })
                .child(side.element())
        });
        let main = main.filter(|_| side.is_none() || beside.is_some());
        let columns =
            (main.is_some() || side.is_some()).then(|| window_head::under_head(palette).children(main).children(side));
        v_flex()
            .id("window")
            .relative()
            .size_full()
            .text_color(palette.foreground)
            .font_family(tokens::UI_FONT)
            // Before the composer types it: a number picks an account in the open switcher.
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| this.account_key(event, cx)))
            // Escape closes the person's menu, as on Desktop.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && this.shell.close_menus() {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            // An open channel takes Escape and its find key first, as on Desktop.
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if !this.shell.has_menu() && !this.settings.open && this.channels.key(&event.keystroke, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(empty_frame(palette, open.then_some(width)))
            .child(self.render_head(palette, window, cx))
            .child(
                div().flex_1().min_h(px(0.)).child(
                    h_flex()
                        .relative()
                        .size_full()
                        .when(open, |row| {
                            let mut style = StyleRefinement::default();
                            style.size.width = Some(px(width).into());
                            style.size.height = Some(relative(1.).into());
                            let content = panel::frame_content(width);
                            let content = if self.settings.open {
                                content.child(self.render_settings_list(width, palette, cx))
                            } else {
                                content
                                    .child(self.shell.sidebar.clone().cached(style))
                                    .child(self.shell.marks.clone())
                                    .child(self.shell.edge_cue.clone())
                            };
                            row.child(panel::frame().w(px(width + frost::GUTTER)).child(content))
                        })
                        .children(columns),
                ),
            )
            // Under the person's menu and the account switcher: a click anywhere else closes them, as on Desktop.
            .when(self.shell.person_menu || self.shell.org_menu.is_some(), |root| {
                root.child(
                    div()
                        .id("menu-veil")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.shell.person_menu = false;
                            this.shell.org_menu = None;
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    }

    fn render_head(&self, palette: Palette, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.sidebar_open(window);
        let covers = open && narrow(window);
        let name = if open { "Hide sidebar" } else { "Show sidebar" };
        let head = window_head::head(open, true, sidebar_width(window))
            .child(
                focusable(bar_button("toggle-sidebar", Lucide::PanelLeft, palette), palette)
                    .aria_label(name)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_sidebar(window, cx))),
            )
            .child(
                focusable(bar_button("search-button", Lucide::Search, palette), palette)
                    .debug_selector(|| "search-button".into())
                    .aria_label("Search")
                    .tip_icon("Search")
                    .on_click(cx.listener(|this, event, window, cx| this.press_search(event, window, cx))),
            )
            .when(!open, |head| {
                head.child(
                    focusable(bar_button("title-new-chat", Lucide::SquarePen, palette), palette)
                        .aria_label("New session")
                        .on_click(cx.listener(|this, _, window, cx| this.new_chat(window, cx))),
                )
                .child(div().w(px(4.)).flex_none())
            })
            .when(open, |head| head.child(div().flex_1()))
            // The browser's own Back and Forward: they move through the same history.
            .child(travel_button(
                "back",
                "Back",
                Lucide::ArrowLeft,
                -1,
                self.history.back(),
                palette,
            ))
            .child(travel_button(
                "forward",
                "Forward",
                Lucide::ArrowRight,
                1,
                self.history.forward(),
                palette,
            ));
        // An empty chat has its question in the middle, and no title.
        let side = !covers && self.side(cx).is_some();
        let heading = self.channels.heading().filter(|_| !covers);
        let assistant = self.render_assistant_head(palette, cx).filter(|_| !covers);
        let chat = !covers && !self.covered();
        let inbox = !covers && self.inbox.open;
        let titled = chat && !self.open().is_empty() && !(side && side_width(window, open).is_none());
        let offers = titled && !side && !self.shell.side_tabs.is_empty() && self.code.is_some();
        window_head::bar().child(
            window_head::content()
                .text_color(palette.foreground)
                .child(head)
                .children(heading)
                .children(assistant)
                .when(titled || inbox, |content| {
                    content.child(
                        window_head::chat_title().pr(px(16.)).h_full().overflow_hidden().child(
                            div()
                                .min_w(px(0.))
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(if inbox {
                                    tr("Inbox")
                                } else {
                                    SharedString::from(self.open().title.clone())
                                }),
                        ),
                    )
                })
                .when(offers, |content| {
                    content.child(
                        focusable(bar_button("toggle-side-pane", Lucide::PanelRightOpen, palette), palette)
                            .mr(px(8.))
                            .debug_selector(|| "toggle-side-pane".into())
                            .tip_icon("Show the Workbench")
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_side(cx))),
                    )
                })
                .when(side, |content| {
                    content.child(self.render_side_head(open, palette, window, cx))
                }),
        )
    }

    /// The side pane of the open session, while it is open.
    fn side<'a>(&self, cx: &'a App) -> Option<&'a Side> {
        let code = self.code.as_ref().filter(|_| !self.covered())?;
        code.read(cx).side()
    }

    fn pick_side(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.shell.side_tab = tab;
        self.sync(cx);
        // A shell takes the keys as it opens, as on Desktop.
        if let Some(Side::Terminal(terminal)) = self.side(cx) {
            let focus = terminal.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
        }
    }

    fn toggle_side(&mut self, cx: &mut Context<Self>) {
        self.shell.side = !self.shell.side;
        self.sync(cx);
    }

    /// The pane's part of the head: its tab, and the way to close it.
    fn render_side_head(
        &self,
        sidebar: bool,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let chosen = self.side(cx).map(Side::tab);
        let names = window.viewport_size().width >= px(SIDE_NAMES);
        let tabs = self.shell.side_tabs.iter().map(|&tab| {
            let chosen = chosen == Some(tab);
            let pill = h_flex()
                .id(("side-tab", tab as usize))
                .debug_selector(move || format!("side-tab-{}", tab.label()))
                .flex_none()
                .h(px(26.))
                .px(px(8.))
                .gap(px(6.))
                .rounded(px(tokens::radius::CONTROL))
                .text_size(px(12.))
                .cursor_pointer()
                .when(chosen, |pill| pill.bg(palette.selected))
                .when(!chosen, |pill| {
                    pill.text_color(palette.muted)
                        .hover(|style| style.bg(palette.hover).text_color(palette.foreground))
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, window, cx| this.pick_side(tab, window, cx)))
                .child(Icon::new(tab.icon()).size(px(14.)))
                .when(names || chosen, |pill| pill.child(tab.label()));
            focusable(pill, palette)
                .aria_label(tab.label())
                .when(!names && !chosen, |pill| pill.tip_icon(tab.label()))
        });
        h_flex()
            .h_full()
            // The first tab's icon sits over the pane's content.
            .pl(px(INSET - 8.))
            .pr(px(8.))
            .gap(px(4.))
            .map(|head| match side_width(window, sidebar) {
                Some(width) => head.flex_none().w(px(width)),
                None => head.flex_1().min_w(px(0.)),
            })
            // The tabs give way first: the button that closes the pane is always in view.
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .gap(px(4.))
                    .overflow_hidden()
                    .children(tabs),
            )
            .child(
                focusable(bar_button("close-side-pane", Lucide::PanelRightClose, palette), palette)
                    .debug_selector(|| "close-side-pane".into())
                    .tip_icon("Hide the Workbench")
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_side(cx))),
            )
    }

    /// The sidebar's panel, which the sidebar's view draws through its host.
    fn render_sidebar_panel(
        &self,
        sb: &Sidebar,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let new_selected = self.open().id.is_none() && !self.covered();
        let new_session = place_row(
            "new-session",
            Lucide::SquarePen,
            tr("New session"),
            new_selected,
            palette,
        );
        // Tab reaches each row, and Enter or Space presses it: the browser has none of Desktop's shortcuts yet.
        let new_session = focusable(new_session, palette)
            .on_click(sb.ask(SidebarEvent::NewSession))
            .into_any_element();
        let board = self.channels.row(sb, narrow(window), palette);
        // First, as on Desktop.
        let assistant = self.assistant.row(sb, palette, cx);
        let inbox = self.inbox.row(palette);
        let inbox = inbox.map(|row| row.on_click(sb.ask(SidebarEvent::OpenInbox)).into_any_element());
        let places = assistant
            .into_iter()
            .chain([new_session])
            .chain(inbox)
            .chain(board)
            .collect();
        let Names {
            person,
            organization,
            personal,
        } = names(self.session());
        let label = panel::org_label(organization.clone(), false, palette);
        let mark = div()
            .size(px(16.))
            .flex_none()
            .rounded(px(4.))
            .flex()
            .items_center()
            .justify_center()
            .bg(palette.selected)
            .text_size(px(8.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(panel::initials(&organization))
            .into_any_element();
        // Desktop's mark for the person's own account.
        let mark = if personal {
            glyph(Lucide::User, palette.icon).size(px(16.)).into_any_element()
        } else {
            mark
        };
        Panel {
            width: sidebar_width(window),
            org: self.render_org(mark, label, palette, cx),
            places,
            selecting: false,
            above_list: Vec::new(),
            below_list: Vec::new(),
            person: self.render_person(person, palette, window, cx).into_any_element(),
        }
        .render(sb, palette, || {
            let mut groups = self.render_chats(sb, palette, cx);
            // Over the sessions, as on Desktop.
            groups.splice(0..0, self.channels.list(sb));
            groups
        })
    }

    /// The person at the foot, as Desktop's: their row opens their menu, and the gear beside it opens Settings.
    fn render_person(
        &self,
        name: SharedString,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let row = focusable(panel::person_row(name, self.shell.person_menu, palette), palette).on_click(cx.listener(
            |this, _, _, cx| {
                this.shell.person_menu = !this.shell.person_menu;
                cx.notify();
            },
        ));
        let leave = if self.is_preview() {
            tr("Leave preview")
        } else {
            tr("Sign out")
        };
        let gear = focusable(icon_button("settings", Lucide::Settings, palette), palette)
            .debug_selector(|| "open-settings".into())
            .aria_label(tr("Settings"))
            .on_click(cx.listener(|this, _, _, cx| this.open_settings(cx)));
        panel::person_foot(row, gear).when(self.shell.person_menu, |foot| {
            let settings = menu_row("menu-settings", Lucide::Settings, tr("Settings"), palette);
            let settings = focusable(settings, palette).on_click(cx.listener(|this, _, _, cx| this.open_settings(cx)));
            let sign_out = menu_row("menu-sign-out", Lucide::LogOut, leave, palette);
            let menu = panel::person_menu(sidebar_width(window), palette)
                .child(settings)
                .child(focusable(sign_out, palette).on_click(cx.listener(|this, _, _, cx| {
                    this.shell.person_menu = false;
                    this.sign_out(cx);
                })));
            foot.child(
                div().absolute().top_0().left(px(8.)).child(
                    deferred(
                        anchored()
                            .anchor(Anchor::BottomLeft)
                            .offset(point(px(0.), px(-4.)))
                            .snap_to_window_with_margin(px(8.))
                            .child(menu),
                    )
                    .with_priority(1),
                ),
            )
        })
    }
}

/// The names the sidebar shows.
#[derive(Debug, PartialEq)]
pub(crate) struct Names {
    pub(crate) person: SharedString,
    pub(crate) organization: SharedString,
    /// The person's own account, which wears a person's mark for a company's initials.
    pub(crate) personal: bool,
}

/// Who is signed in, and where. Until Gateway has said who this is, and when that read failed, the person is "You" and
/// the organization has its name from the sign-in. Without a sign-in, the preview's sample names.
pub(crate) fn names(session: Option<&Session>) -> Names {
    let Some(session) = session else {
        return Names {
            person: "Preview".into(),
            organization: tr("Personal"),
            personal: true,
        };
    };
    let account = session.account.as_ref();
    let personal = account.is_some_and(|account| account.personal());
    Names {
        person: account
            .and_then(|account| account.person())
            .map_or_else(|| tr("You"), SharedString::from),
        organization: if personal {
            tr("Personal")
        } else {
            account
                .and_then(|account| account.organization())
                .unwrap_or(&session.tenant.name)
                .to_string()
                .into()
        },
        personal,
    }
}

/// Back or Forward in the head: `by` steps through the tab's history.
#[cfg_attr(not(target_family = "wasm"), allow(unused_variables))]
fn travel_button(
    id: &'static str,
    name: &'static str,
    icon: Lucide,
    by: i32,
    enabled: bool,
    palette: Palette,
) -> Stateful<Div> {
    nav_button(id, icon, enabled, palette)
        .aria_label(name)
        .when(enabled, |button| {
            focusable(button, palette).on_click(move |_, _, _| {
                #[cfg(target_family = "wasm")]
                crate::browser::travel(by);
            })
        })
}

/// The window's ground and, with a `sidebar` width, the sidebar's empty card. The page's loading shell (`web/index.html`) draws
/// the same frame, so nothing moves when the app takes over.
pub fn empty_frame(palette: Palette, sidebar: Option<f32>) -> impl IntoElement {
    let look = Look::at(Frost::OPAQUE, &palette);
    div()
        .absolute()
        .inset_0()
        .child(frost::ground(look, |window, paint| paint(window)))
        .children(sidebar.map(|width| panel::card().w(px(width)).child(frost::panel(look))))
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn the_sidebar_names_the_person_once_gateway_says_who_they_are() {
        let mut session: Session =
            serde_json::from_str(r#"{"token":"t","tenant":{"name":"Acme","slug":"acme"}}"#).expect("a session");
        let shown = |session: &Session| {
            let names = names(Some(session));
            (names.person.to_string(), names.organization.to_string(), names.personal)
        };
        // Still loading, or the read failed.
        assert_eq!(shown(&session), ("You".into(), "Acme".into(), false));

        let account = |json: &str| Some(serde_json::from_str(json).expect("an account"));
        session.account = account(
            r#"{"user":{"name":"Ada Lovelace","email":"ada@example.com"},"tenant":{"name":"Acme Labs","kind":"company"}}"#,
        );
        assert_eq!(shown(&session), ("Ada Lovelace".into(), "Acme Labs".into(), false));

        session.account =
            account(r#"{"user":{"email":"ada@example.com"},"tenant":{"name":"Ada's account","kind":"personal"}}"#);
        assert_eq!(shown(&session), ("ada".into(), "Personal".into(), true));
    }
}
