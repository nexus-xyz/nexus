//! Desktop's window in the browser: its frame, its head and its sidebar, drawn by the crates Desktop draws them with
//! (`nexus_desktop_ui::window_head`, `nexus-desktop-sidebar`). The browser has the person's cloud chats and no local
//! sessions, so the sidebar shows the places and rows the browser can act on: New session, and the chats in the
//! default section, "General". What Desktop shows on top of that (Search, Inbox, Artifacts, projects, Code sessions)
//! comes as each view moves to a crate that builds for the browser.

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_client_core::chat::{SessionSummary, epoch_day, epoch_ms};
use nexus_desktop_sidebar::edge_cue::{Cue, EdgeCue, Snapshot, Target};
use nexus_desktop_sidebar::filter::SidebarFilter;
use nexus_desktop_sidebar::host::SidebarHost;
use nexus_desktop_sidebar::panel::{self, Panel};
use nexus_desktop_sidebar::rows::{ROW_TEXT, place_row};
use nexus_desktop_sidebar::session_drop::Place;
use nexus_desktop_sidebar::view::{Sidebar, SidebarEvent};
use nexus_desktop_sidebar::{chat_rows, sessions_list};
use nexus_desktop_ui::buttons::{focusable_inside, glyph};
use nexus_desktop_ui::frost::{self, Frost, Look};
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::palette::{Palette, ThemeChoice};
use nexus_desktop_ui::status_marks::Marks;
use nexus_desktop_ui::tokens;
use nexus_desktop_ui::window_head::{self, bar_button, nav_button};

use crate::app::{NexusWeb, chat_title, narrow};
use crate::gateway::{ChatSummary, Session};

/// The default section's name, as Desktop's sidebar shows the section that holds the chats in no project.
const GENERAL: &str = "General";
/// The default section's id (`project_groups::DEFAULT_SECTION`).
const SECTION: &str = "general";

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
            let palette = palette(window);
            app.render_sidebar_panel(sidebar, palette, window, cx)
        }))
    }

    fn theme(&self, _: &App) -> Option<ThemeChoice> {
        Some(ThemeChoice::System)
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

/// Desktop's palette, solid: the browser has no Transparency setting and no colour theme yet.
pub fn palette(window: &Window) -> Palette {
    Palette::nexus(is_dark(window))
}

pub fn is_dark(window: &Window) -> bool {
    Palette::is_dark(ThemeChoice::System, window.appearance())
}

/// The sidebar's width: Desktop's, or the whole window when it is narrow.
pub fn sidebar_width(window: &Window) -> f32 {
    if narrow(window) {
        f32::from(window.viewport_size().width) - frost::GUTTER
    } else {
        tokens::SIDEBAR
    }
}

/// What the window holds for its frame: the sidebar's view, and whether it and the person's menu are open.
pub struct Shell {
    pub sidebar: Entity<Sidebar>,
    pub open: bool,
    pub person_menu: bool,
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
            marks: overlay,
            edge_cue,
        };
        (shell, subscription)
    }
}

/// A chat as the sidebar's rows read it.
pub fn summary(chat: &ChatSummary) -> SessionSummary {
    SessionSummary {
        id: chat.id.clone(),
        title: chat_title(chat),
        day: epoch_day(&chat.updated_at),
        at_ms: epoch_ms(&chat.updated_at),
    }
}

impl NexusWeb {
    fn on_sidebar_event(&mut self, event: &SidebarEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let SidebarEvent::NewSession = event {
            self.new_chat(window, cx);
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
        v_flex()
            .id("window")
            .relative()
            .size_full()
            .text_color(palette.foreground)
            .font_family(tokens::UI_FONT)
            // Escape closes the person's menu, as on Desktop.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && this.shell.person_menu {
                    this.shell.person_menu = false;
                    cx.stop_propagation();
                    cx.notify();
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
                            row.child(
                                panel::frame().w(px(width + frost::GUTTER)).child(
                                    panel::frame_content(width)
                                        .child(self.shell.sidebar.clone().cached(style))
                                        .child(self.shell.marks.clone())
                                        .child(self.shell.edge_cue.clone()),
                                ),
                            )
                        })
                        .children(main.map(|main| window_head::under_head(palette).child(main))),
                ),
            )
            // Under the person's menu: a click anywhere else closes it, as on Desktop.
            .when(self.shell.person_menu, |root| {
                root.child(
                    div()
                        .id("menu-veil")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.shell.person_menu = false;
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
                focusable_inside(bar_button("toggle-sidebar", Lucide::PanelLeft, palette), palette)
                    .aria_label(name)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_sidebar(window, cx))),
            )
            .when(!open, |head| {
                head.child(
                    focusable_inside(bar_button("title-new-chat", Lucide::SquarePen, palette), palette)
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
        let titled = !covers && !self.open().is_empty();
        window_head::bar().child(window_head::content().text_color(palette.foreground).child(head).when(
            titled,
            |content| {
                content.child(
                    window_head::chat_title().pr(px(16.)).h_full().overflow_hidden().child(
                        div()
                            .min_w(px(0.))
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(self.open().title.clone()),
                    ),
                )
            },
        ))
    }

    /// The sidebar's panel, which the sidebar's view draws through its host.
    fn render_sidebar_panel(
        &self,
        sb: &Sidebar,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let new_selected = self.open().id.is_none();
        let new_session = place_row(
            "new-session",
            Lucide::SquarePen,
            tr("New session"),
            new_selected,
            palette,
        );
        // Tab reaches each row, and Enter or Space presses it: the browser has none of Desktop's shortcuts yet.
        let places = vec![
            focusable_inside(new_session, palette)
                .on_click(sb.ask(SidebarEvent::NewSession))
                .into_any_element(),
        ];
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
            // The switcher's text: the browser has one organization per address, so nothing to switch here.
            org: div()
                .text_size(px(ROW_TEXT))
                .font_weight(FontWeight::MEDIUM)
                .child(panel::org_plain(mark, label))
                .into_any_element(),
            places,
            selecting: false,
            above_list: Vec::new(),
            below_list: Vec::new(),
            person: self.render_person(person, palette, window, cx).into_any_element(),
        }
        .render(sb, palette, || vec![self.render_general(sb, palette, cx)])
    }

    /// The default section: its head, which folds it, and the chats in it, newest first, five and the open one until
    /// "Show N more".
    fn render_general(&self, sb: &Sidebar, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let folded = sb.folded_sections.contains(SECTION);
        let mut chats: Vec<SessionSummary> = self.chats().iter().map(summary).collect();
        chats.sort_by_key(|chat| std::cmp::Reverse(chat.at_ms.unwrap_or(i64::MIN)));
        let open = self.open().id.clone();
        let keep: Vec<bool> = chats.iter().map(|chat| Some(&chat.id) == open.as_ref()).collect();
        let (shown, hidden) = sessions_list::limited(&keep, sb.section_show_all.contains(SECTION));
        let head = focusable_inside(chat_rows::section_head(SECTION, palette), palette)
            .cursor_pointer()
            .on_click(sb.on(|sb, _, _, cx| {
                let folded = sb.folded_sections.contains(SECTION);
                sb.fold_section(SECTION, !folded, cx);
            }))
            .child(div().flex_1().min_w(px(0.)).truncate().child(tr(GENERAL)));
        let rows = chats
            .iter()
            .zip(shown)
            .filter(|(_, shown)| *shown && !folded)
            .map(|(chat, _)| {
                let selected = Some(&chat.id) == open.as_ref();
                let answering = selected && self.open().streaming.is_some();
                let row = chat_rows::chat_row(sb, chat, selected, answering, false, None, true, palette);
                focusable_inside(row, palette)
                    .on_click(cx.listener({
                        let id = chat.id.clone();
                        move |this, event: &ClickEvent, _, cx| {
                            let modifiers = event.modifiers();
                            if modifiers.control || modifiers.platform {
                                this.open_chat_in_new_tab(&id, cx);
                            } else {
                                this.open_chat(id.clone(), cx);
                            }
                        }
                    }))
                    .on_aux_click(cx.listener({
                        let id = chat.id.clone();
                        move |this, event: &ClickEvent, _, cx| {
                            if event.is_middle_click() {
                                this.open_chat_in_new_tab(&id, cx);
                            }
                        }
                    }))
                    .into_any_element()
            });
        let more = (hidden > 0 && !folded).then(|| {
            focusable_inside(
                chat_rows::show_more_link("section-show-more-general".into(), palette),
                palette,
            )
            .on_click(sb.on(|sb, _, _, cx| {
                sb.section_show_all.insert(SECTION.into());
                cx.notify();
            }))
            .child(div().underline().child(sessions_list::show_more_label(hidden)))
        });
        let empty = self.chats().is_empty().then(|| {
            div()
                .px(px(8.))
                .pt(px(4.))
                .pb(px(8.))
                .text_size(px(12.5))
                .text_color(palette.faint)
                .child(tr("Your chats show here."))
        });
        v_flex()
            .mt(px(nexus_desktop_sidebar::rows::HEAD_GAP))
            .child(head)
            .children(rows)
            .children(more)
            .children(empty)
            .into_any_element()
    }

    /// The person at the foot, as Desktop's: their row opens their menu, which signs out. The browser has no settings
    /// page yet, so the gear beside it is left out.
    fn render_person(
        &self,
        name: SharedString,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let row = focusable_inside(panel::person_row(name, self.shell.person_menu, palette), palette).on_click(
            cx.listener(|this, _, _, cx| {
                this.shell.person_menu = !this.shell.person_menu;
                cx.notify();
            }),
        );
        let leave = if self.is_preview() {
            tr("Leave preview")
        } else {
            tr("Sign out")
        };
        panel::person_foot(row, div()).when(self.shell.person_menu, |foot| {
            let sign_out = nexus_desktop_sidebar::rows::menu_row("menu-sign-out", Lucide::LogOut, leave, palette);
            let menu = panel::person_menu(sidebar_width(window), palette).child(
                focusable_inside(sign_out, palette).on_click(cx.listener(|this, _, _, cx| {
                    this.shell.person_menu = false;
                    this.sign_out(cx);
                })),
            );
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
struct Names {
    person: SharedString,
    organization: SharedString,
    /// The person's own account, which wears a person's mark for a company's initials.
    personal: bool,
}

/// Who is signed in, and where. Until Gateway has said who this is, and when that read failed, the person is "You" and
/// the organization has its name from the sign-in. Without a sign-in, the preview's sample names.
fn names(session: Option<&Session>) -> Names {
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
            focusable_inside(button, palette).on_click(move |_, _, _| {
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
