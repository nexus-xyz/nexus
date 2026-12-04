//! The sections the person made, drawn over the projects (Claude's "New section", canon
//! `interfaces.sessions.sidebar.custom-sections`): each a plain head, as Pinned's and Recents' (`sidebar::group_head`),
//! with the sessions moved into it under it, from any project. Their rows are the projects' rows. A section does not
//! fold; past five rows it shows "Show N more", and a row that needs the person or runs always shows, as in a project.
//! Which rows go where is `session_sections.rs`; the sections themselves are kept with the sidebar's order
//! (`project_groups.rs`).

use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::session_sections::Filed;
use super::sidebar::{ROW, SESSION_INDENT, Sidebar, group_head};
use super::{View, Workspace};
use crate::code::{CodeSession, Status};
use crate::i18n::tr;
use crate::palette::Palette;
use crate::project_groups::section_key;

impl Workspace {
    /// The sections, top first, each with its rows. A search shows only the sections it found sessions in.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_sections(
        &self,
        sb: &Sidebar,
        filed: Vec<Filed<'_>>,
        filtering: bool,
        now_ms: i64,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        filed
            .into_iter()
            .filter(|filed| !filtering || !filed.sessions.is_empty())
            .map(|filed| self.render_section(sb, filed, filtering, now_ms, palette, window, cx))
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_section(
        &self,
        sb: &Sidebar,
        filed: Filed<'_>,
        filtering: bool,
        now_ms: i64,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let section = filed.section;
        let key = section_key(&section.id);
        // The order the person dragged them in; a search lists them as found. Rows do not move under the pointer
        // (`sidebar_hold.rs`), as a project's.
        let active = if filtering {
            filed.sessions
        } else {
            let ordered = super::session_order::arrange(filed.sessions, self.groups.groups.session_order(&key));
            self.hold_sessions(sb, &key, ordered, cx)
        };
        let moment = cx.background_executor().now();
        let full_tree = super::session_tree::tree(&active);
        let expanded = sb.section_show_all.contains(&section.id);
        let (shown, hidden) = self.shown_in_list(&full_tree, filtering || expanded, cx);
        let tree = keep_shown(&full_tree, &shown);
        let gliding = sb.hold.moving(&key, moment);
        let rows = super::sidebar_marks::in_place_while(gliding, || {
            let crews = super::session_tree::in_crew(&tree);
            let rows: Vec<(AnyElement, usize)> = tree
                .iter()
                .zip(crews)
                .map(|((session, depth), crew)| {
                    let row = self.render_session_row_at(sb, session, *depth, crew, None, now_ms, palette, window, cx);
                    let open = super::sidebar_filter::Open::Code(session.id.clone());
                    let row = self.filter_cursor_mark(sb, row, &open, palette);
                    let row = sb.hold.draw(&key, &session.id, row, moment, window);
                    (row, *depth)
                })
                .collect();
            super::session_tree::nest(rows, palette)
        });
        let show_more = (hidden > 0).then(|| {
            let id = section.id.clone();
            show_more_link(format!("section-show-more-{id}"), palette)
                .on_click(sb.on(move |sb, _, _, cx| {
                    sb.section_show_all.insert(id.clone());
                    cx.notify();
                }))
                .child(div().underline().child(super::sessions_list::show_more_label(hidden)))
        });
        // An empty section says how to fill it, in one quiet line (board M2).
        let empty = active.is_empty().then(|| {
            div()
                .px(px(8.))
                .pt(px(4.))
                .pb(px(8.))
                .text_size(px(12.5))
                .text_color(palette.faint)
                .child(tr("Move sessions here from their ⋯ menu, or drag them."))
        });
        let head = group_head(section.name.clone(), palette)
            .id(SharedString::from(format!("section-{}", section.id)))
            .debug_selector({
                let id = section.id.clone();
                move || format!("section-{id}")
            });
        v_flex()
            .child(head)
            .children(rows)
            .children(show_more)
            .children(empty)
            .into_any_element()
    }

    /// Which top rows of a list (a project's or a section's) show, and how many hide under "Show N more": five, each
    /// with its linked rows, and any that is open, needs the person, runs or is pinned (`sessions_list::limited`).
    pub(super) fn shown_in_list(
        &self,
        tree: &[(&CodeSession, usize)],
        all: bool,
        cx: &mut Context<Self>,
    ) -> (Vec<bool>, usize) {
        let mut keep: Vec<bool> = Vec::new();
        for (session, depth) in tree {
            if *depth == 0 || keep.is_empty() {
                keep.push(false);
            }
            let open = matches!(&self.view, View::Code(view) if view.id == session.id);
            let loud = matches!(self.session_mark(session, cx), Status::NeedsYou | Status::Running);
            *keep.last_mut().expect("a top row") |= open || loud || session.pinned;
        }
        super::sessions_list::limited(&keep, all)
    }
}

/// The rows of `tree` whose top row `shown` keeps.
pub(super) fn keep_shown<'a>(tree: &[(&'a CodeSession, usize)], shown: &[bool]) -> Vec<(&'a CodeSession, usize)> {
    let mut top = 0;
    tree.iter()
        .copied()
        .enumerate()
        .filter(|(at, (_, depth))| {
            if *depth == 0 && *at > 0 {
                top += 1;
            }
            shown.get(top).copied().unwrap_or(true)
        })
        .map(|(_, row)| row)
        .collect()
}

/// "Show N more" under a list (a project's or a section's), in the rows' column.
pub(super) fn show_more_link(id: String, palette: Palette) -> Stateful<Div> {
    gpui_kit::component::h_flex()
        .id(SharedString::from(id.clone()))
        .debug_selector(move || id)
        .h(px(ROW))
        .pl(px(SESSION_INDENT))
        .text_size(px(12.5))
        .text_color(palette.muted)
        .cursor_pointer()
        .hover(|style| style.text_color(palette.foreground))
}

#[cfg(test)]
#[path = "sidebar_sections_tests.rs"]
mod tests;
