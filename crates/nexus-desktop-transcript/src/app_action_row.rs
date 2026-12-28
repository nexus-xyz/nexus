//! An agent's app action, drawn as what it did and not as the line with ids the agent reads. The workbench records
//! each one as a `Notice` of kind `appAction` (`nexus_workbench::app_actions::undo`). Its row says "Archived 20
//! sessions", then the titles of the first things it touched, then Undo while the change can still be undone. A change
//! that touched more than one thing folds: open, it lists one row per thing, which opens it when its owner can.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::buttons::{ghost_button, glyph};
use nexus_desktop_ui::fold_rows::{INDENT, head_row};
use nexus_desktop_ui::motion;
use nexus_desktop_ui::palette::Palette;
use nexus_session_types::event::{AppActionNotice, AppActionTarget};

use crate::rows::Click;
use crate::tool_rows::step_row;

/// How many titles the row names before it counts the rest.
pub const NAMED: usize = 3;
/// How many characters of an id stand in for a title that is not known.
const SHORT_ID: usize = 10;

/// What an app action's row says.
#[derive(Debug, PartialEq, Eq)]
pub struct Words {
    /// "Archived 20 sessions": the action's words, with a capital.
    pub verb: String,
    /// "Fix login race, Plan Q1 docs, Bump gpui": the first titles the verb does not already say.
    pub names: String,
    /// "+17": how many more it touched; None when the names say them all.
    pub more: Option<String>,
    /// Every thing it touched, with its title or its short id, for the open fold.
    pub rows: Vec<(String, String)>,
}

/// The row's words. `title` gives a thing's title as the app knows it now: a session renamed since shows its new name.
/// Without one, the title it had when the action ran, or else the start of its id.
pub fn words(notice: &AppActionNotice, title: impl Fn(&str) -> Option<String>) -> Words {
    let rows: Vec<(String, String)> = notice
        .targets
        .iter()
        .map(|target| (target.id.clone(), name(target, &title)))
        .collect();
    // A rename or a delete already names its one thing ("renamed a session to “Docs”").
    let unsaid: Vec<&str> = rows
        .iter()
        .map(|(_, title)| title.as_str())
        .filter(|title| !notice.done.contains(title))
        .collect();
    let more = unsaid.len().saturating_sub(NAMED);
    Words {
        verb: capital(&notice.done),
        names: unsaid.iter().take(NAMED).copied().collect::<Vec<_>>().join(", "),
        more: (more > 0).then(|| format!("+{more}")),
        rows,
    }
}

fn name(target: &AppActionTarget, title: &impl Fn(&str) -> Option<String>) -> String {
    match title(&target.id).filter(|title| !title.is_empty()) {
        Some(title) => title,
        None if !target.title.is_empty() => target.title.clone(),
        None => target.id.chars().take(SHORT_ID).collect(),
    }
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// What the row's right end offers for the change's undo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndoLook {
    /// Undo: the change has one, and it has not run out.
    Offer,
    /// A later row says the change was undone.
    Undone,
    /// No undo, or it ran out: nothing, so no button that only fails.
    Quiet,
}

/// A click on one thing's row in the open fold.
pub type OpenClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// What a click on each part of the row does. A part with no click does not show its control, or does nothing.
pub struct Clicks<T, U> {
    pub toggle: Option<T>,
    pub undo: Option<U>,
    /// Each thing's click, in the order of [`Words::rows`]. A missing one, or None: that row opens nothing.
    pub open: Vec<Option<OpenClick>>,
}

/// The row of an app action, at transcript row `ix`, as `said` says it.
pub fn app_action_row<T: Click, U: Click>(
    ix: usize,
    said: &Words,
    open: bool,
    look: UndoLook,
    palette: Palette,
    clicks: Clicks<T, U>,
) -> AnyElement {
    let end = right_end(ix, look, palette, clicks.undo);
    let folds = said.rows.len() > 1;
    let names = (!said.names.is_empty()).then(|| {
        div()
            .flex_1()
            .min_w(px(0.))
            .truncate()
            .text_size(px(13.))
            .text_color(palette.faint)
            .child(match &said.more {
                Some(more) => format!("{} {more}", said.names),
                None => said.names.clone(),
            })
    });
    let head = if folds {
        head_row("app-action", ix as i64, &said.verb, None, open, 0, palette)
            .when_some(names, |row, names| row.child(names))
            .when_some(clicks.toggle, |row, toggle| row.on_click(toggle))
    } else {
        let verb = div()
            .text_color(palette.muted)
            .child(said.verb.clone())
            .into_any_element();
        step_row(
            ("app-action", ix),
            glyph(Lucide::AppWindow, palette.faint),
            verb,
            "",
            palette,
        )
        .when_some(names, |row, names| row.child(names))
    };
    let head = head
        .child(div().flex_1())
        .when_some(end, |row, end| row.child(end))
        .debug_selector(move || format!("app-action-{ix}"));
    if !folds {
        return head.into_any_element();
    }
    let opens = clicks.open.into_iter().chain(std::iter::repeat_with(|| None));
    let rows: Vec<AnyElement> = said
        .rows
        .iter()
        .zip(opens)
        .enumerate()
        .map(|(nth, ((_, title), open))| target_row(ix, nth, title, open, palette))
        .collect();
    // Each fold's rows have ids of their own.
    let body = v_flex()
        .id(("app-action-rows", ix))
        .w_full()
        .pl(px(INDENT))
        .children(rows);
    v_flex()
        .w_full()
        .child(head)
        .child(motion::reveal(
            ("app-action-body", ix),
            open,
            Some(body.into_any_element()),
        ))
        .into_any_element()
}

fn right_end(ix: usize, look: UndoLook, palette: Palette, undo: Option<impl Click>) -> Option<AnyElement> {
    match (look, undo) {
        (UndoLook::Offer, Some(undo)) => Some(
            ghost_button(("app-action-undo", ix), "Undo", palette)
                .on_click(move |event, window, cx| {
                    // The row under it opens the fold; this only undoes.
                    cx.stop_propagation();
                    undo(event, window, cx);
                })
                .into_any_element(),
        ),
        (UndoLook::Undone, _) => Some(
            div()
                .flex_none()
                .text_size(px(13.))
                .text_color(palette.faint)
                .child("Undone")
                .into_any_element(),
        ),
        _ => None,
    }
}

fn target_row(ix: usize, nth: usize, title: &str, open: Option<OpenClick>, palette: Palette) -> AnyElement {
    let row = step_row(
        ("app-action-target", nth),
        glyph(Lucide::AppWindow, palette.faint),
        None,
        "",
        palette,
    )
    .child(
        div()
            .flex_1()
            .min_w(px(0.))
            .truncate()
            .text_size(px(13.))
            .text_color(palette.foreground)
            .child(title.to_string()),
    )
    .debug_selector(move || format!("app-action-{ix}-{nth}"));
    match open {
        Some(open) => row.cursor_pointer().on_click(open).into_any_element(),
        None => row.into_any_element(),
    }
}

#[cfg(test)]
#[path = "app_action_row_tests.rs"]
mod tests;
