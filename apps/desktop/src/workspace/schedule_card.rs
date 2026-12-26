//! An agent's request to turn a schedule on (`request_schedule_enable`), on the confirm card over the composer
//! (`action_card.rs`): the whole schedule, its prompt folded, and a way to Settings. Only a click on Turn on turns it
//! on: the card takes no keyboard shortcut for it.
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_workbench::hidden_chars::show_hidden;
use nexus_workbench::schedules::approval::ScheduleCard;
use nexus_workbench::schedules::{Overlap, RUNS_WHILE_OPEN};

use super::code_dock::answer_button;
use super::code_title::code_meter::{agent_name, permissions};
use super::{View, Workspace};
use crate::palette::Palette;

/// The card's label and value rows, in the order it shows them. The overlap and time-limit rows show only when they
/// differ from a new schedule's (skip, no limit), so the usual card keeps its height.
pub(super) fn rows(card: &ScheduleCard) -> Vec<(&'static str, String)> {
    let pick = |on: bool, yes: &str, no: &str| if on { yes } else { no }.to_string();
    let mut rows = vec![
        ("Agent", agent_name(card.agent).to_string()),
        ("Model", card.model.clone().unwrap_or_else(|| "Default model".into())),
        (
            "Permission mode",
            permissions(card.agent, card.permission_mode).to_string(),
        ),
        (
            "Runs in",
            pick(card.worktree, "A new worktree each run", "The project's folder"),
        ),
        ("When", crate::pages::describe_when(&card.when)),
        (
            "Next run",
            card.next_run.clone().unwrap_or_else(|| "Only when started".into()),
        ),
        ("Runs a day", format!("At most {}", card.max_runs_per_day)),
        (
            "Missed runs",
            pick(card.catch_up, "Runs once when Nexus is back", "Skipped"),
        ),
        ("Webhook", pick(card.webhook, "On", "Off")),
    ];
    // In a project that is a folder of repositories: the one each run works in, part of what the person approves.
    if let Some(repo) = &card.repo {
        rows.insert(4, ("Repository", repo.clone()));
    }
    let overlap = match card.overlap {
        Overlap::Skip => None,
        Overlap::Queue => Some("One waits for the last run to end"),
        Overlap::Allow => Some("Run beside the last run"),
    };
    if let Some(overlap) = overlap {
        rows.push(("Overlapping runs", overlap.to_string()));
    }
    if let Some(minutes) = card.timeout_minutes {
        rows.push(("Time limit", format!("Stopped after {minutes} minutes")));
    }
    for (_, value) in &mut rows {
        *value = show_hidden(value).into_owned();
    }
    rows
}

/// The schedule under the card's question: its title, rows, folded prompt, and Settings.
pub(super) fn render_schedule(
    card: &ScheduleCard,
    unfolded: bool,
    palette: Palette,
    cx: &mut Context<Workspace>,
) -> Div {
    let schedule_id = card.schedule_id.clone();
    let facts = rows(card).into_iter().map(|(label, value)| {
        h_flex()
            .gap(px(8.))
            .items_start()
            .child(div().w(px(128.)).flex_none().text_color(palette.muted).child(label))
            .child(div().flex_1().min_w_0().child(value))
    });
    v_flex()
        .gap(px(4.))
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .child(show_hidden(&card.title).into_owned()),
        )
        .children(facts)
        .child(
            h_flex()
                .gap(px(8.))
                .child(
                    answer_button(
                        "schedule-prompt",
                        if unfolded { "Hide prompt" } else { "Show prompt" },
                        false,
                        true,
                        palette,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let View::Code(view) = &mut this.view {
                            view.action_card.details = !view.action_card.details;
                            cx.notify();
                        }
                    })),
                )
                .child(
                    // Settings › Schedules, at this schedule, as the sidebar's "waiting for you" opens it.
                    answer_button("schedule-settings", "Open in Settings", false, true, palette)
                        .debug_selector(|| "schedule-settings".into())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            crate::pages::focus_schedule(&schedule_id);
                            this.open_dest(super::settings_registry::Dest::Schedules, window, cx);
                        })),
                )
                // A static line beside the buttons, so the card is no taller than before.
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(palette.muted)
                        .child(RUNS_WHILE_OPEN),
                ),
        )
        .when(unfolded, |element| {
            element.child(
                div()
                    .id("schedule-prompt-text")
                    .max_h(px(180.))
                    .overflow_y_scroll()
                    .child(show_hidden(&card.prompt).into_owned()),
            )
        })
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use nexus_workbench::event::{PermissionMode, SessionAgent, Via};
    use nexus_workbench::schedules::When;

    use super::*;

    fn card(worktree: bool, next_run: Option<&str>) -> ScheduleCard {
        ScheduleCard {
            schedule_id: "s_1".into(),
            title: "Weekly report".into(),
            prompt: "Write the weekly report".into(),
            agent: SessionAgent::Claude,
            via: Via::Nexus,
            model: None,
            permission_mode: PermissionMode::AcceptEdits,
            worktree,
            repo: None,
            when: When::Weekly {
                days: vec![1],
                minute: 9 * 60,
            },
            next_run_at: next_run.map(|_| 0),
            next_run: next_run.map(String::from),
            max_runs_per_day: 12,
            catch_up: true,
            webhook: false,
            overlap: Overlap::Skip,
            timeout_minutes: None,
        }
    }

    fn value(rows: &[(&str, String)], label: &str) -> String {
        rows.iter()
            .find(|(each, _)| *each == label)
            .map(|(_, value)| value.clone())
            .unwrap_or_else(|| panic!("no {label} row"))
    }

    #[test]
    fn the_rows_say_where_and_when_it_runs() {
        let shown = rows(&card(true, Some("Mon 2 Nov 2026, 09:00 (UTC+00:00)")));
        assert_eq!(value(&shown, "Runs in"), "A new worktree each run");
        assert_eq!(value(&shown, "When"), "Mon at 09:00");
        assert_eq!(value(&shown, "Next run"), "Mon 2 Nov 2026, 09:00 (UTC+00:00)");
        assert_eq!(value(&shown, "Model"), "Default model");
        let manual = rows(&card(false, None));
        assert_eq!(value(&manual, "Runs in"), "The project's folder");
        assert_eq!(value(&manual, "Next run"), "Only when started");
        assert!(!shown.iter().any(|(label, _)| *label == "Repository"));
        let in_repo = rows(&ScheduleCard {
            repo: Some("api".into()),
            ..card(true, None)
        });
        assert_eq!(value(&in_repo, "Repository"), "api");
    }

    #[test]
    fn the_rows_name_a_loosened_overlap_or_a_time_limit() {
        let usual = rows(&card(true, None));
        assert!(
            !usual
                .iter()
                .any(|(label, _)| *label == "Overlapping runs" || *label == "Time limit")
        );
        let loose = rows(&ScheduleCard {
            overlap: Overlap::Allow,
            timeout_minutes: Some(90),
            ..card(true, None)
        });
        assert_eq!(value(&loose, "Overlapping runs"), "Run beside the last run");
        assert_eq!(value(&loose, "Time limit"), "Stopped after 90 minutes");
    }
}
