//! The sessions in the sidebar: the default section, "General", with the chats, each project with its Code sessions
//! (`session_rows.rs`), the archived ones under them, and each row's menu with Rename, Archive and Delete, as Desktop
//! has them. A Code session's menu also ends it, and one that was put aside comes back from there.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_client_core::chat::SessionSummary;
use nexus_desktop_sidebar::rows::{HEAD_GAP, MENU_ROW_HEIGHT, ROW, ROW_TEXT, SESSION_INDENT, small_button};
use nexus_desktop_sidebar::view::Sidebar;
use nexus_desktop_sidebar::{chat_rows, sessions_list};
use nexus_desktop_transcript::read::now_ms;
use nexus_desktop_ui::buttons::{focusable, glyph};
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::menu::{MenuTrigger as _, menu_box, menu_divider, menu_item_hover};
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::tokens;
use nexus_protocol::rows::{SessionKind, SessionRow};
use nexus_session_types::attention::Mark;
use nexus_session_types::code_sessions::Aside;
use nexus_view_models::millis;
use nexus_view_models::sidebar::{GroupKind, Row, Sidebar as SidebarModel};

use crate::app::NexusWeb;
use crate::code::has_ended;
use crate::session_rows::{self, arrangement};

/// The default section's name, as Desktop's sidebar shows the section that holds the chats in no project.
const GENERAL: &str = "General";
/// The default section's id (`project_groups::DEFAULT_SECTION`).
pub(crate) const SECTION: &str = "general";

/// What is open on a chat's row.
pub enum RowOpen {
    Menu {
        chat: String,
        /// It asks before it does this.
        confirm: Option<Final>,
    },
    Rename {
        chat: String,
        input: Entity<InputState>,
        _events: Subscription,
    },
}

/// What a row's menu does that nothing takes back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Final {
    /// A Code session's agent stops for good.
    End,
    Delete,
}

/// The line over the projects, as Desktop's.
fn projects_head(palette: Palette) -> AnyElement {
    h_flex()
        .debug_selector(|| "projects-head".into())
        .h(px(28.))
        .mt(px(16.))
        .pl(px(8.))
        .text_xs()
        .text_color(palette.faint)
        .child(tr("Projects"))
        .into_any_element()
}

impl NexusWeb {
    /// The sidebar's sections.
    pub(crate) fn render_chats(&self, sb: &Sidebar, palette: Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let sidebar = self.arranged(&arrangement(sb), cx);
        let mut sections = vec![self.render_general(sb, &sidebar, palette, cx)];
        let projects = sidebar.groups.iter().filter(|group| group.kind == GroupKind::Project);
        // An empty project is here to start its first session.
        let starts = self.starts_code(cx);
        let mut projects = projects.filter(|group| starts || !group.rows.is_empty()).peekable();
        sections.extend(projects.peek().is_some().then(|| projects_head(palette)));
        sections.extend(projects.map(|group| self.render_project(sb, group, palette, cx)));
        sections.extend(self.render_archived(sb, &sidebar.archived, palette, cx));
        sections
    }

    /// The default section: its head, which folds it, and the sessions in no project, five and the open one until
    /// "Show N more".
    fn render_general(
        &self,
        sb: &Sidebar,
        sidebar: &SidebarModel,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let folded = sb.folded_sections.contains(SECTION);
        let group = sidebar.groups.iter().find(|group| group.kind == GroupKind::Section);
        let mut chats: Vec<&Row> = group.iter().flat_map(|group| &group.rows).collect();
        let mut hidden = group.map_or(0, |group| group.hidden);
        // The browser has no place of its own yet for the sessions put aside on Desktop: they come last.
        let aside = sidebar.snoozed.iter().chain(&sidebar.settled);
        if sb.section_show_all.contains(SECTION) {
            chats.extend(aside);
        } else {
            hidden += aside.count();
        }
        let head = focusable(chat_rows::section_head(SECTION, palette), palette)
            .cursor_pointer()
            .on_click(sb.on(|sb, _, _, cx| {
                let folded = sb.folded_sections.contains(SECTION);
                sb.fold_section(SECTION, !folded, cx);
            }))
            .child(div().flex_1().min_w(px(0.)).truncate().child(tr(GENERAL)));
        let empty = chats.is_empty() && self.cloud.read(cx).has_loaded();
        let rows = chats
            .iter()
            .filter(|_| !folded)
            .map(|chat| self.render_row(sb, chat, false, palette, cx))
            .collect::<Vec<_>>();
        let more = (hidden > 0 && !folded).then(|| {
            focusable(
                chat_rows::show_more_link("section-show-more-general".into(), palette),
                palette,
            )
            .on_click(sb.on(|sb, _, _, cx| {
                sb.section_show_all.insert(SECTION.into());
                cx.notify();
            }))
            .child(div().underline().child(sessions_list::show_more_label(hidden)))
        });
        let empty = empty.then(|| {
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

    /// The archived chats, folded, at the end: the way to one put away by mistake. Nothing when there are none.
    fn render_archived(
        &self,
        sb: &Sidebar,
        archived: &[Row],
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if archived.is_empty() {
            return None;
        }
        let head = focusable(chat_rows::section_head("archived", palette), palette)
            .cursor_pointer()
            .on_click(sb.on(|sb, _, _, cx| {
                sb.archived_open = !sb.archived_open;
                cx.notify();
            }))
            .child(div().flex_1().min_w(px(0.)).truncate().child(tr("Archived")));
        let rows = archived.iter().filter(|_| sb.archived_open);
        Some(
            v_flex()
                .mt(px(HEAD_GAP))
                .child(head)
                .children(rows.map(|chat| self.render_row(sb, chat, true, palette, cx)))
                .into_any_element(),
        )
    }

    pub(crate) fn render_row(
        &self,
        sb: &Sidebar,
        chat: &Row,
        archived: bool,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = chat.id.clone();
        if let Some(RowOpen::Rename { chat, input, .. }) = &self.shell.row
            && *chat == id
        {
            return rename_field(input, palette).into_any_element();
        }
        // The sample chats are not Nexus's to change.
        let changes = !self.is_preview();
        let menu = self.menu_of(&id);
        let more = changes.then(|| {
            let (is, toggled) = (id.clone(), id.clone());
            small_button(SharedString::from(format!("chat-more-{id}")), Lucide::Ellipsis, palette)
                .aria_label(tr("More actions"))
                .menu_trigger(
                    menu.is_some(),
                    cx,
                    move |this: &Self| this.menu_of(&is).is_some(),
                    move |this, _, cx| this.toggle_row_menu(&toggled, cx),
                )
                .into_any_element()
        });
        let row = if chat.kind == SessionKind::Code {
            focusable(session_rows::row(sb, chat, menu.is_some(), more, palette), palette)
        } else {
            // The list can hear of a new answer after the chat does.
            let answering = chat.mark == Mark::Running || (chat.open && self.open().streaming.is_some());
            let summary = SessionSummary {
                id: id.clone(),
                title: chat.title.clone(),
                day: None,
                at_ms: None,
            };
            chat_rows::chat_row(sb, &summary, chat.open, answering, menu.is_some(), more, true, palette)
        };
        let (opens, tab, asks) = (id.clone(), id.clone(), id.clone());
        let row = row
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                let modifiers = event.modifiers();
                if modifiers.control || modifiers.platform {
                    this.open_chat_in_new_tab(&opens, cx);
                } else {
                    this.open_chat(opens.clone(), cx);
                }
            }))
            .on_aux_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if event.is_middle_click() {
                    this.open_chat_in_new_tab(&tab, cx);
                }
            }))
            .when(changes, |row| {
                row.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.toggle_row_menu(&asks, cx);
                    }),
                )
            })
            .children(menu.map(|confirm| self.render_row_menu(chat, archived, confirm, palette, cx)));
        session_rows::with_caption(row, chat, palette)
    }

    /// Whether `chat`'s menu is open, and what it asks about.
    fn menu_of(&self, id: &str) -> Option<Option<Final>> {
        match &self.shell.row {
            Some(RowOpen::Menu { chat, confirm }) if chat == id => Some(*confirm),
            _ => None,
        }
    }

    pub(crate) fn toggle_row_menu(&mut self, id: &str, cx: &mut Context<Self>) {
        self.shell.row = self.menu_of(id).is_none().then(|| RowOpen::Menu {
            chat: id.to_owned(),
            confirm: None,
        });
        cx.notify();
    }

    fn render_row_menu(
        &self,
        chat: &Row,
        archived: bool,
        confirm: Option<Final>,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = &chat.id;
        let body = menu_box("chat-row-menu", 220., palette)
            .debug_selector(|| "chat-row-menu".into())
            .text_size(px(ROW_TEXT))
            // A press in the menu is not one on the row under it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.shell.row = None;
                cx.notify();
            }));
        let ask = |id: &'static str, icon: Lucide, label: &'static str, what: Final, cx: &mut Context<Self>| {
            let chat = chat.id.clone();
            item(id, icon, label, true, palette).on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.shell.row = Some(RowOpen::Menu {
                    chat: chat.clone(),
                    confirm: Some(what),
                });
                cx.notify();
            }))
        };
        let body = if let Some(what) = confirm {
            let keep = item("chat-keep", Lucide::X, "Keep", false, palette).on_click(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.shell.row = None;
                cx.notify();
            }));
            let (id, icon, label, question) = match what {
                Final::End => (
                    "chat-end-it",
                    Lucide::Square,
                    "End",
                    "End it? Its agent stops, and you cannot go on with it. The conversation stays here.",
                ),
                Final::Delete => ("chat-delete-it", Lucide::Trash, "Delete", "Delete it and its messages?"),
            };
            let yes = item(id, icon, label, true, palette).on_click(cx.listener({
                let id = chat.id.clone();
                move |this, _, _, cx| {
                    cx.stop_propagation();
                    match what {
                        Final::End => this.end_session(&id, cx),
                        Final::Delete => this.delete_chat(&id, cx),
                    }
                }
            }));
            body.child(div().px(px(8.)).py(px(6.)).child(tr(question)))
                .child(h_flex().justify_end().gap(px(4.)).child(keep).child(yes))
        } else {
            let row = self.cloud.read(cx).row(id).cloned();
            let back = row.as_ref().and_then(put_aside).map(|aside| {
                let (icon, label) = match aside {
                    Aside::Snoozed => (Lucide::AlarmClockOff, "Unsnooze"),
                    Aside::Settled => (Lucide::ListPlus, "Keep in list"),
                };
                let id = id.clone();
                item("chat-bring-back", icon, label, false, palette).on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.shell.row = None;
                    this.cloud.update(cx, |cloud, cx| cloud.bring_back(&id, aside, cx));
                    cx.notify();
                }))
            });
            let ends = row.is_some_and(|row| row.kind == SessionKind::Code && !has_ended(&row));
            let end = ends.then(|| ask("chat-end", Lucide::Square, "End session…", Final::End, cx));
            let rename = item("chat-rename", Lucide::Pencil, "Rename", false, palette).on_click(cx.listener({
                let (id, title) = (id.clone(), chat.title.clone());
                move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.rename(id.clone(), title.clone(), window, cx);
                }
            }));
            let (icon, label) = if archived {
                (Lucide::ArchiveRestore, "Restore from the archive")
            } else {
                (Lucide::Archive, "Archive")
            };
            let archive = item("chat-archive", icon, label, false, palette).on_click(cx.listener({
                let id = id.clone();
                move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.shell.row = None;
                    this.cloud.update(cx, |cloud, cx| cloud.archive(&id, !archived, cx));
                    cx.notify();
                }
            }));
            let delete = ask("chat-delete", Lucide::Trash, "Delete…", Final::Delete, cx);
            body.children(back)
                .when(!archived, |body| body.child(rename))
                .child(archive)
                .child(menu_divider(palette))
                .children(end)
                .child(delete)
        };
        div().absolute().right_0().top(px(ROW)).child(
            deferred(
                anchored()
                    .anchor(Anchor::TopRight)
                    .offset(point(px(0.), px(2.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(body),
            )
            .with_priority(1),
        )
    }

    /// Puts a field with the title in the chat's row. Enter renames; leaving the field changes nothing.
    pub(crate) fn rename(&mut self, id: String, title: String, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_value(title, window, cx);
            state.set_scroll_offset(point(px(f32::MIN), px(0.)), cx);
            state
        });
        let events = cx.subscribe_in(&input, window, |this, input, event: &InputEvent, window, cx| {
            let done = match event {
                InputEvent::PressEnter { .. } => Some(input.read(cx).value().trim().to_string()),
                InputEvent::Blur => None,
                _ => return,
            };
            let Some(RowOpen::Rename { chat, .. }) = this.shell.row.take() else {
                return;
            };
            if let Some(title) = done {
                this.cloud.update(cx, |cloud, cx| cloud.rename(&chat, title, cx));
                this.composer.update(cx, |composer, cx| composer.focus(window, cx));
            }
            cx.notify();
        });
        input.update(cx, |state, cx| state.focus(window, cx));
        self.shell.row = Some(RowOpen::Rename {
            chat: id,
            input,
            _events: events,
        });
        cx.notify();
    }

    fn end_session(&mut self, id: &str, cx: &mut Context<Self>) {
        self.shell.row = None;
        self.cloud.update(cx, |cloud, cx| cloud.end(id, cx));
        cx.notify();
    }

    pub(crate) fn delete_chat(&mut self, id: &str, cx: &mut Context<Self>) {
        self.shell.row = None;
        if self.open().id.as_deref() == Some(id) {
            self.start_chat(cx);
        }
        self.cloud.update(cx, |cloud, cx| cloud.delete(id, cx));
        cx.notify();
    }
}

/// How people put this session aside, now.
fn put_aside(row: &SessionRow) -> Option<Aside> {
    let listing = row.listing.as_ref()?;
    if listing
        .snoozed_until
        .as_ref()
        .is_some_and(|until| millis(until) > now_ms())
    {
        return Some(Aside::Snoozed);
    }
    listing.settled.then_some(Aside::Settled)
}

/// A menu's row, red for one that destroys.
fn item(id: &'static str, icon: Lucide, label: &'static str, danger: bool, palette: Palette) -> Stateful<Div> {
    let row = h_flex()
        .id(id)
        .debug_selector(move || id.into())
        .h(px(MENU_ROW_HEIGHT))
        .px(px(8.))
        .gap(px(8.))
        .rounded(px(tokens::radius::CONTROL))
        .cursor_pointer()
        .when(danger, |row| row.text_color(palette.destructive))
        .hover(|style| menu_item_hover(style, palette))
        .child(glyph(icon, if danger { palette.destructive } else { palette.icon }).size(px(16.)))
        .child(tr(label));
    focusable(row, palette)
}

/// The kit's field starts its text this far in, with no frame too.
const FIELD_INSET: f32 = 10.;

/// A chat's row while its name is written. The text stays where the row has it.
fn rename_field(input: &Entity<InputState>, palette: Palette) -> Div {
    h_flex()
        .h(px(ROW))
        .pl(px(SESSION_INDENT - FIELD_INSET))
        .pr(px(8.))
        .rounded(px(tokens::radius::CONTROL))
        .bg(palette.selected)
        .text_size(px(ROW_TEXT))
        .child(div().flex_1().min_w(px(0.)).child(Input::new(input).appearance(false)))
}
