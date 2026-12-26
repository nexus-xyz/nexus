//! The plan the agent wants to start on (`plan-card.tsx`'s `PlanPanel`): the plan, a line for what to change, and the
//! canon's four answers.

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::h_flex;
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::aimed::aimed;
use nexus_desktop_ui::card_buttons::{answer_button, card, card_head, reason_field, text_button};
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::palette::Palette;
use nexus_session_types::event::PermissionMode;
use nexus_session_types::hidden_chars::show_hidden;

use super::fitted;

/// The canon's answers to a plan (`canon_transcript.py`, Claude's plan approval), each with the mode it sets. The first
/// is the primary one.
pub const PLAN_ANSWERS: [(&str, PermissionMode); 3] = [
    ("Yes, and use auto mode", PermissionMode::Auto),
    ("Yes, auto-accept edits", PermissionMode::AcceptEdits),
    ("Yes, manually approve edits", PermissionMode::Default),
];
/// The plan's last answer: deny it, with what to change.
pub const KEEP_PLANNING: &str = "No, keep planning";

/// What the card shows.
pub struct PlanCard<'a> {
    /// The request it answers.
    pub request: &'a str,
    /// Who asks.
    pub name: &'a str,
    pub plan: &'a str,
    /// The plan as it reads ([`plan_body`]).
    pub body: Option<AnyElement>,
    /// What to change, sent with "No, keep planning".
    pub change: &'a Entity<InputState>,
    /// The canon's four answers. False: the three of before them.
    pub canon: bool,
    /// The app can start another session with the plan.
    pub elsewhere: bool,
    /// Why the last answer failed.
    pub problem: AnyElement,
    /// The tallest the card may be. The plan scrolls in it, and the answers stay in view.
    pub room: f32,
}

/// What a click on the card does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanAct {
    /// Approve the plan, then leave plan mode for this one.
    Implement(PermissionMode),
    KeepPlanning,
    /// Implement it in a new session.
    Elsewhere,
}

pub type OnPlan = Rc<dyn Fn(PlanAct, &mut Window, &mut App)>;

pub fn plan_card(card_: PlanCard<'_>, on: &OnPlan, palette: Palette) -> AnyElement {
    let PlanCard {
        request,
        name,
        plan,
        body,
        change,
        canon,
        elsewhere,
        problem,
        room,
    } = card_;
    let click = |act: PlanAct| {
        let on = on.clone();
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| on(act, window, cx)
    };
    let empty = plan.trim().is_empty();
    fitted(card(palette), room)
        .child(card_head(
            Lucide::Map,
            tr("{name} has a plan and wants to start on it").replace("{name}", name),
            palette,
        ))
        .when_some(plan_title(plan), |card, title| {
            let title = show_hidden(&title).into_owned();
            card.child(div().text_size(px(15.)).font_weight(FontWeight::MEDIUM).child(title))
        })
        .when_some(body, |card, body| {
            card.child(
                div()
                    .id("plan-body")
                    .flex_shrink(1.)
                    .max_h(px(340.))
                    .overflow_y_scroll()
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(10.))
                    .bg(palette.background)
                    .text_size(px(13.5))
                    .line_height(px(21.))
                    .child(body),
            )
        })
        .when(empty, |card| {
            card.child(
                div()
                    .text_size(px(13.))
                    .text_color(palette.faint)
                    .child(tr("The plan came with no text.")),
            )
        })
        .child(problem)
        // What to change gets its own line: the answers beside it left it too narrow to read.
        .child(h_flex().w_full().child(reason_field(change, palette)))
        .child({
            let row = h_flex().flex_wrap().gap(px(8.));
            if canon {
                row.children(PLAN_ANSWERS.into_iter().enumerate().map(|(ix, (label, mode))| {
                    let button = answer_button(("plan-yes", ix), label, ix == 0, true, palette)
                        .debug_selector(move || format!("plan-yes-{ix}"))
                        .on_click(click(PlanAct::Implement(mode)));
                    aimed(&format!("plan-yes-{ix}"), request, button)
                }))
                .child(
                    answer_button("plan-keep", KEEP_PLANNING, false, true, palette)
                        .debug_selector(|| "plan-keep".into())
                        .border_color(gpui_kit::transparent_black())
                        .on_click(click(PlanAct::KeepPlanning)),
                )
                .when(elsewhere, |row| {
                    let button = text_button("plan-elsewhere", "Implement in a new session", false, palette)
                        .ml_auto()
                        .when(empty, |button| button.opacity(0.4))
                        .when(!empty, |button| button.on_click(click(PlanAct::Elsewhere)));
                    row.child(aimed("plan-elsewhere", request, button))
                })
            } else {
                row.child(
                    answer_button("plan-keep", tr("Keep planning"), false, true, palette)
                        .debug_selector(|| "plan-keep".into())
                        .on_click(click(PlanAct::KeepPlanning)),
                )
                .when(elsewhere, |row| {
                    let label = tr("Implement in a new session");
                    let button = answer_button("plan-elsewhere", label, false, !empty, palette)
                        .on_click(click(PlanAct::Elsewhere));
                    row.child(aimed("plan-elsewhere", request, button))
                })
                .child(aimed(
                    "plan-implement",
                    request,
                    answer_button("plan-implement", tr("Implement"), true, true, palette)
                        .debug_selector(|| "plan-implement".into())
                        .on_click(click(PlanAct::Implement(PermissionMode::AcceptEdits))),
                ))
            }
        })
        .into_any_element()
}

/// The plan's first heading, or its first line, without the Markdown (`planTitle`).
pub fn plan_title(plan: &str) -> Option<String> {
    let lines: Vec<&str> = plan.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    let line = lines.iter().find(|line| heading(line).is_some()).or(lines.first())?;
    let mut title = heading(line).unwrap_or(line).trim();
    for prefix in ["proposed plan", "plan"] {
        if title.len() > prefix.len()
            && title.is_char_boundary(prefix.len())
            && title[..prefix.len()].eq_ignore_ascii_case(prefix)
        {
            let rest = title[prefix.len()..].trim_start();
            if let Some(rest) = rest.strip_prefix([':', '-', '–', '—']) {
                title = rest.trim();
            }
        }
    }
    let title: String = title.chars().filter(|c| !matches!(c, '*' | '_' | '`')).collect();
    let title = title.trim().to_string();
    (!title.is_empty()).then_some(title)
}

/// A Markdown heading's text (`# Title`), or None for another line.
fn heading(line: &str) -> Option<&str> {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    ((1..=6).contains(&hashes) && line[hashes..].starts_with(char::is_whitespace)).then(|| line[hashes..].trim())
}

/// The plan under its title, as the card shows it: without the heading the title came from, when that heading leads
/// (`planBody`), and with hidden characters written out.
pub fn plan_body(plan: &str) -> String {
    let plan = &show_hidden(plan);
    let lines: Vec<&str> = plan.lines().collect();
    let Some(first) = lines.iter().position(|line| !line.trim().is_empty()) else {
        return plan.to_string();
    };
    if heading(lines[first].trim()).is_none() {
        return plan.to_string();
    }
    lines[first + 1..]
        .iter()
        .skip_while(|line| line.trim().is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
