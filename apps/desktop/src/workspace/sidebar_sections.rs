//! The sections the person made, drawn over the projects (Claude's "New section", canon
//! `interfaces.sessions.sidebar.custom-sections`): each a plain head, as Pinned's and Recents' (`sidebar::group_head`),
//! with the sessions moved into it under it, from any project. Their rows are the projects' rows. A section does not
//! fold; past five rows it shows "Show N more", and a row that needs the person or runs always shows, as in a project.
//! Which rows go where is `session_sections.rs`; the sections themselves are kept with the sidebar's order
//! (`project_groups.rs`).

use std::rc::Rc;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::overlay::OverlaySlot as _;
use super::session_drag::RowSlot;
use super::session_drop::{Facts, Place, Target};
use super::session_sections::Filed;
use super::sidebar::{ROW, SESSION_INDENT, Sidebar, group_head};
use super::{View, Workspace};
use crate::code::{CodeSession, Status};
use crate::i18n::tr;
use crate::motion;
use crate::palette::Palette;
use crate::project_groups::{Section, section_key};

/// A section's name being edited in its head. `new`: the section was just made, so Esc takes it away again while it
/// is empty.
pub(super) struct SectionRenaming {
    pub id: String,
    pub new: bool,
    pub input: Entity<InputState>,
    pub _subscription: Subscription,
}

impl Workspace {
    /// New section, from a project's menu or a session's Move to section page: a head over the projects with its name
    /// to type (board M2). From a session's menu, the session goes in it.
    pub(super) fn new_section(&mut self, moving: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay.close_project_menu();
        self.overlay.close_session_menu();
        self.finish_section_rename(false, cx);
        let id = self
            .groups
            .groups
            .add_section(&tr("New section"), crate::code::now_ms());
        self.save_groups();
        if let Some(session) = moving {
            self.move_to_section(&session, Some(id.clone()), cx);
        }
        self.begin_section_rename(&id, true, window, cx);
    }

    /// Edit section `id`'s name in its head: Enter or a click away saves it, Esc keeps the old one.
    pub(super) fn begin_section_rename(&mut self, id: &str, new: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self
            .groups
            .groups
            .sections()
            .iter()
            .find(|section| section.id == id)
            .map(|section| section.name.clone())
        else {
            return;
        };
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_value(name, window, cx);
            state
        });
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.finish_section_rename(false, cx);
            }
        });
        input.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        self.org_scope.project_ui.section_renaming = Some(SectionRenaming {
            id: id.to_string(),
            new,
            input,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Ends the section rename going on, saving its name, or, `cancel`led, keeping the old one. A new section left
    /// empty and unnamed goes away again. False when no rename went on.
    pub(super) fn finish_section_rename(&mut self, cancel: bool, cx: &mut Context<Self>) -> bool {
        let Some(renaming) = self.org_scope.project_ui.section_renaming.take() else {
            return false;
        };
        let name = renaming.input.read(cx).value().trim().to_string();
        let empty = self.groups.groups.section_sessions(&renaming.id).is_empty();
        if renaming.new && empty && (cancel || name.is_empty()) {
            self.groups.groups.remove_section(&renaming.id);
        } else if !cancel && !name.is_empty() {
            self.groups.groups.rename_section(&renaming.id, &name);
        }
        self.save_groups();
        cx.notify();
        true
    }

    /// Move to section: session `id` into section `to`, or, with None, back to its own project. It asks the drop's
    /// rule (`session_drop.rs`), so the menu does what dragging the row there does.
    pub(super) fn move_to_section(&mut self, id: &str, to: Option<String>, cx: &mut Context<Self>) {
        self.overlay.close_session_menu();
        let Some(session) = self.session_by_id(id) else {
            cx.notify();
            return;
        };
        let drag = Facts {
            id: session.id.clone(),
            project: session.project_id.clone(),
            from: self.listed_place(session),
            pinned: session.pinned,
            linked: session.parent.is_some(),
            with: Vec::new(),
        };
        let target = match to {
            Some(section) => Target::Section(section),
            None => Target::Project {
                lead: session.project_id.clone(),
                members: Rc::from(vec![session.project_id.clone()]),
            },
        };
        if let Some(plan) = super::session_drop::plan(&drag, &target) {
            self.land_session(&drag, &target, &plan, cx);
        }
        cx.notify();
    }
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
        // The order on screen, for a drop that moves one of them; a search's partial list moves none.
        let listed: Option<Rc<[String]>> =
            (!filtering).then(|| active.iter().map(|session| session.id.clone()).collect());
        let place = Place::Section(section.id.clone());
        let rows = super::sidebar_marks::in_place_while(gliding, || {
            let crews = super::session_tree::in_crew(&tree);
            let at: Vec<(&str, usize)> = tree
                .iter()
                .map(|(session, depth)| (session.id.as_str(), *depth))
                .collect();
            let families = super::session_tree::families(&at);
            let pinned: std::collections::HashMap<&str, bool> = active
                .iter()
                .map(|session| (session.id.as_str(), session.pinned))
                .collect();
            let rows: Vec<(AnyElement, usize)> = tree
                .iter()
                .zip(crews)
                .zip(&families)
                .map(|(((session, depth), crew), (top, last))| {
                    let row = self.render_session_row_at(sb, session, *depth, crew, None, now_ms, palette, window, cx);
                    let open = super::sidebar_filter::Open::Code(session.id.clone());
                    let row = self.filter_cursor_mark(sb, row, &open, palette);
                    // A section's row is a drop target as a project's is (`session_drop.rs`): it takes any session.
                    let slot = listed.clone().map(|listed| RowSlot {
                        project: key.clone(),
                        section: Some(section.id.clone()),
                        members: Rc::from(Vec::new()),
                        listed,
                        top: top.to_string(),
                        last: last.to_string(),
                        pinned: pinned.get(top).copied().unwrap_or(session.pinned),
                    });
                    let row = self.drag_row(sb, row, session, place.clone(), *depth, slot, palette, cx);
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
        let target = || Target::Section(section.id.clone());
        let head = self.render_section_head(section, palette);
        // The head takes a dropped session, and so does the foot under the rows, as a project's do.
        let head = self.drop_zone(sb, head, format!("section-head-{}", section.id), target(), palette, cx);
        let foot = v_flex().flex_none().children(show_more).children(empty);
        let foot = self.drop_zone(
            sb,
            foot.into_any_element(),
            format!("section-foot-{}", section.id),
            target(),
            palette,
            cx,
        );
        v_flex().child(head).children(rows).child(foot).into_any_element()
    }

    /// A section's head: its name, as Pinned's head (canon `head()`), or the field that names it while it is renamed
    /// (board M2). A section just made arrives over `motion::arrive`.
    fn render_section_head(&self, section: &Section, palette: Palette) -> AnyElement {
        let selector = format!("section-{}", section.id);
        let renaming = self
            .org_scope
            .project_ui
            .section_renaming
            .as_ref()
            .filter(|renaming| renaming.id == section.id);
        let head = match renaming {
            Some(renaming) => group_head(SharedString::default(), palette).child(
                div()
                    .id("section-rename")
                    .debug_selector(|| "section-rename".into())
                    .flex_1()
                    .min_w(px(0.))
                    // A click in the field edits it, and goes no further.
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(Input::new(&renaming.input).appearance(false)),
            ),
            None => group_head(section.name.clone(), palette),
        }
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector);
        match renaming {
            Some(renaming) if renaming.new => {
                motion::arrive(head, SharedString::from(format!("section-arrive-{}", section.id)), 4.)
                    .into_any_element()
            }
            _ => head.into_any_element(),
        }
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
