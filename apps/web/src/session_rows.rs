//! A project in the sidebar with its Code sessions, as Desktop's: its head folds it and counts them, subsessions hang
//! under the session that started them, and each row ends in its state's mark.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_sidebar::rows::{
    CHILD_INDENT, ROW, SESSION_INDENT, handoff_caption, hint, project_count, project_head, row_mark, small_button,
    state_slot, thread_row_marked,
};
use nexus_desktop_sidebar::session_tree::{self, HANDOFF_CAPTION_HEIGHT, Nested};
use nexus_desktop_sidebar::view::Sidebar;
use nexus_desktop_sidebar::{chat_rows, sessions_list};
use nexus_desktop_transcript::marks::maker_mark;
use nexus_desktop_ui::buttons::{disclosure, focusable, glyph, icon_slot};
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::motion;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::status_marks::status_mark;
use nexus_desktop_ui::tooltip::Tip as _;
use nexus_protocol::rows::SessionKind;
use nexus_session_types::code_sessions::Status;
use nexus_session_types::event::SessionAgent;
use nexus_view_models::sidebar::{Arrangement, DEFAULT_SECTION, Group, Row, project_key};

use crate::app::NexusWeb;
use crate::chat_list::SECTION;

/// The person's folds in the sidebar, as the shared rules take them.
pub fn arrangement(sb: &Sidebar) -> Arrangement {
    let general = || format!("section:{DEFAULT_SECTION}");
    let mut arrangement = Arrangement::default();
    arrangement
        .folded
        .extend(sb.folded_projects.iter().map(|id| project_key(id)));
    arrangement
        .show_all
        .extend(sb.project_show_all.iter().map(|id| project_key(id)));
    if sb.section_show_all.contains(SECTION) {
        arrangement.show_all.insert(general());
    }
    arrangement.folded_sessions.extend(sb.folded_parents.iter().cloned());
    arrangement
}

impl NexusWeb {
    /// A project and its sessions, five and the ones that need the person until "Show N more".
    pub(crate) fn render_project(
        &self,
        sb: &Sidebar,
        group: &Group,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (id, more) = (group.id.clone(), group.id.clone());
        let total = self.sessions_in(&group.id, cx);
        let mark = group.mark.map(Status::from).and_then(row_mark);
        let head = focusable(project_head(&group.id, palette), palette)
            .on_click(sb.on(move |sb, _, _, cx| {
                let folded = sb.folded_projects.contains(&id);
                sb.fold_project(&id, !folded, cx);
            }))
            .child(icon_slot(glyph(
                if group.folded {
                    Lucide::Folder
                } else {
                    Lucide::FolderOpen
                },
                palette.icon,
            )))
            .child(div().flex_1().min_w(px(0.)).truncate().child(group.name.clone()))
            .children(mark.map(|mark| status_mark(&format!("project-{}", group.id), mark, palette)))
            .children((total > 0).then(|| project_count(&group.id, total, palette)))
            .when(self.starts_code(cx), |head| {
                self.with_plus(head, sb, group, palette, cx)
            });
        let section = v_flex().child(head);
        if group.folded {
            return section.into_any_element();
        }
        let rows = group.rows.iter().map(|row| {
            let height = ROW + if row.from.is_some() { HANDOFF_CAPTION_HEIGHT } else { 0. };
            let nested = Nested { height, unfolded: 1. };
            (self.render_row(sb, row, false, palette, cx), row.depth, nested)
        });
        let rows = session_tree::nest(rows.collect(), palette);
        let show_more = (group.hidden > 0).then(|| {
            focusable(
                chat_rows::show_more_link(format!("project-show-more-{more}"), palette),
                palette,
            )
            .on_click(sb.on(move |sb, _, _, cx| {
                sb.project_show_all.insert(more.clone());
                cx.notify();
            }))
            .child(div().underline().child(sessions_list::show_more_label(group.hidden)))
        });
        section.children(rows).children(show_more).into_any_element()
    }

    /// A project's head with "+", which slides in under the pointer, as Desktop's. It starts a session there.
    fn with_plus(
        &self,
        head: Stateful<Div>,
        sb: &Sidebar,
        group: &Group,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        const WIDTH: f32 = 22.;
        let (hovers, starts) = (group.id.clone(), group.id.clone());
        let tip: SharedString = tr("New session in {project}, in the cloud")
            .replace("{project}", &group.name)
            .into();
        let selector = format!("project-new-{}", group.id);
        let plus = small_button(SharedString::from(selector.clone()), Lucide::Plus, palette)
            .debug_selector(move || selector)
            .aria_label(tip.clone())
            .tip_icon(tip)
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.start_in(starts.clone(), window, cx);
            }));
        let reveal = sb.project_hover_motion.get(&group.id).copied().unwrap_or_default();
        let frame = div().flex_none().overflow_hidden().child(plus);
        head.on_hover(sb.on(move |sb, hovered: &bool, _, cx| {
            let motion = sb.project_hover_motion.entry(hovers.clone()).or_default();
            motion.retarget(if *hovered { 1. } else { 0. }, motion::UI);
            cx.notify();
        }))
        // A press can land where "+" is going before it is there. This keeps that press from folding the project.
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right(px(8.))
                .w(px(WIDTH))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
        )
        .child(
            reveal.draw(frame, format!("project-actions-{}", group.id), |frame, value| {
                // No row gap while it is closed, so the count rests at the row's end.
                frame.w(px(WIDTH * value)).ml(px(-8. * (1. - value))).opacity(value)
            }),
        )
    }

    /// How many sessions the project holds, in sight or not.
    fn sessions_in(&self, project: &str, cx: &App) -> usize {
        let sidebar = self.whole(cx);
        let groups = &sidebar.groups;
        let group = groups.iter().find(|group| group.key == project_key(project));
        group.map_or(0, |group| group.rows.len())
    }
}

/// A session's row: its title and name, a pin, its subsessions' caret and count, and its state's mark, whose place
/// `more` takes under the pointer. `answering`: an answer arrives now, whatever the list says.
pub fn row(
    sb: &Sidebar,
    session: &Row,
    answering: bool,
    menu_open: bool,
    more: Option<AnyElement>,
    palette: Palette,
) -> Stateful<Div> {
    let indent = indent(session);
    // A subsession that waits on the person shows on its parent's row too, folded or not.
    let status = if session.family.needs_you_below {
        Status::NeedsYou
    } else if answering {
        Status::Running
    } else {
        Status::from(session.mark)
    };
    let actions_open = menu_open || sb.hovered_chat.as_deref() == Some(session.id.as_str());
    let caret = (session.family.children > 0).then(|| {
        let id = session.id.clone();
        let selector = format!("session-fold-{id}");
        h_flex()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .flex_none()
            .h_full()
            .items_center()
            .gap(px(4.))
            .mr(px(6.))
            .cursor_pointer()
            .on_click(sb.on(move |sb, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                sb.toggle_parent_fold(&id, cx);
            }))
            .child(disclosure(
                SharedString::from(format!("session-caret-{}", session.id)),
                !session.folded,
                palette.icon,
            ))
            .child(hint(session.family.children.to_string(), palette))
    });
    // The agent's logo, beside the state's mark. An older session of Nexus itself has none, as on Desktop.
    let agent = session.agent.as_deref().filter(|_| session.kind != SessionKind::Chat);
    let agent = agent.and_then(SessionAgent::parse).map(|agent| {
        let selector = format!("session-agent-{}", session.id);
        state_slot(Some(maker_mark(agent.maker(), 12., palette))).debug_selector(move || selector)
    });
    let mark = row_mark(status).map(|mark| status_mark(&session.id, mark, palette));
    let state = match more.filter(|_| actions_open) {
        Some(more) => Some(more),
        // At rest the logo ends the row. A row with no logo keeps the empty place, so the titles end in one column.
        None if mark.is_none() && agent.is_some() => None,
        None => Some(state_slot(mark).into_any_element()),
    };
    let id = session.id.clone();
    thread_row_marked(
        SharedString::from(format!("code-{}", session.id)),
        session.title.clone().into(),
        session.name.as_deref(),
        None,
        None,
        session.open,
        false,
        // Desktop's hover card says the whole title. The browser has no card, so the title does.
        true,
        None,
        palette,
    )
    .on_hover(sb.on(move |sb, hovered: &bool, _, cx| {
        if *hovered {
            sb.hovered_chat = Some(id.clone());
        } else if sb.hovered_chat.as_ref() == Some(&id) {
            sb.hovered_chat = None;
        }
        cx.notify();
    }))
    .pl(px(indent))
    .when(session.pinned, |row| {
        row.child(glyph(Lucide::Pin, palette.faint).size(px(12.)))
    })
    .child(
        h_flex()
            .flex_none()
            .h_full()
            .items_center()
            .gap(px(6.))
            .children(agent)
            .children(caret)
            .children(state),
    )
}

/// `row` with the line under it that says who handed the session its work, when one did.
pub fn with_caption(row: impl IntoElement, session: &Row, palette: Palette) -> AnyElement {
    match &session.from {
        Some(from) => v_flex()
            .child(row)
            .child(handoff_caption(from.clone(), indent(session), palette))
            .into_any_element(),
        None => row.into_any_element(),
    }
}

fn indent(session: &Row) -> f32 {
    if session.depth > 0 {
        CHILD_INDENT
    } else {
        SESSION_INDENT
    }
}
