//! A project in the sidebar with its Code sessions, as Desktop's: its head folds it and counts them, subsessions hang
//! under the session that started them, and each row ends in its state's mark.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_sidebar::rows::{
    CHILD_INDENT, ROW, SESSION_INDENT, handoff_caption, hint, project_count, project_head, row_mark, state_slot,
    thread_row_marked,
};
use nexus_desktop_sidebar::session_tree::{self, HANDOFF_CAPTION_HEIGHT, Nested};
use nexus_desktop_sidebar::view::Sidebar;
use nexus_desktop_sidebar::{chat_rows, sessions_list};
use nexus_desktop_transcript::marks::maker_mark;
use nexus_desktop_ui::buttons::{disclosure, focusable_inside, glyph};
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::status_marks::status_mark;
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
        let mark = group.mark.map(Status::from).and_then(row_mark);
        let head = focusable_inside(project_head(&group.id, palette), palette)
            .on_click(sb.on(move |sb, _, _, cx| {
                let folded = sb.folded_projects.contains(&id);
                sb.fold_project(&id, !folded, cx);
            }))
            .child(glyph(
                if group.folded {
                    Lucide::Folder
                } else {
                    Lucide::FolderOpen
                },
                palette.icon,
            ))
            .child(div().flex_1().min_w(px(0.)).truncate().child(group.name.clone()))
            .children(mark.map(|mark| status_mark(&format!("project-{}", group.id), mark, palette)))
            .child(project_count(&group.id, self.sessions_in(&group.id, cx), palette));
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
            focusable_inside(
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

    /// How many sessions the project holds, in sight or not.
    fn sessions_in(&self, project: &str, cx: &App) -> usize {
        let mut all = Arrangement::default();
        all.show_all.insert(project_key(project));
        let groups = self.arranged(&all, cx).groups;
        let group = groups.iter().find(|group| group.key == project_key(project));
        group.map_or(0, |group| group.rows.len())
    }
}

/// A Code session's row: its title and name, a pin, its subsessions' caret and count, and its state's mark, whose place
/// `more` takes under the pointer.
pub fn row(sb: &Sidebar, session: &Row, menu_open: bool, more: Option<AnyElement>, palette: Palette) -> Stateful<Div> {
    let indent = indent(session);
    // A subsession that waits on the person shows on its parent's row too, folded or not.
    let status = if session.family.needs_you_below {
        Status::NeedsYou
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
    // The agent's logo, beside the state's mark.
    let agent = session.agent.as_deref().and_then(SessionAgent::parse).map(|agent| {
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
