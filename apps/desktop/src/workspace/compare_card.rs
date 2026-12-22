//! The compare card (board P4): when one parent turn started two subsessions or more on one task (one `group_id` and
//! the same prompt: one task sent to several agents or models), the parent's transcript shows one card in place of
//! their `start_session` rows, where each would show its own subsession card (`subsession_card.rs`). Subsessions one
//! turn started on different tasks keep their own cards (board P2). Its header says what the attempts were for, how
//! many there are and how many are done, with Stop all while any still works; a row per attempt gives its mark, agent,
//! model and state, its summary, "+14 −3 · 1 file · Tests: …", and Keep this one and Diff once done, or Open ↗ while it
//! works. Keep this one merges that attempt into the parent and discards the others (`subsession_merge.rs`).
//!
//! PRODUCT DECISION, not canon: the canon has no compare card in the transcript (the lead flagged it as a decision).
//! It is built only from canon parts: the frame, header line, Stop all and marks of the transcript's group card over
//! sub-agents (`crew_line/group.rs`; canon_transcript.py `agents`), and the per-attempt content and actions of the
//! Workbench's comparison group (canon_workbench_more.py `compare_group`: mark, agent, model, diff line, Open session,
//! Pick this one), worded as the spec's P4 board says. Its rules are `compare_card/rules.rs`.

pub(super) mod checks;
mod rules;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_workbench::event::ThreadSummary;

use super::{View, Workspace};
use crate::code::{Block, Mark, ToolCall};
use crate::pages::ui;
use crate::palette::Palette;
use crate::ui::tooltip::Tip as _;
use nexus_workbench::verify::Reason;
use nexus_workbench::verify_judge::JudgePick;
pub(super) use rules::CompareSlot;
use rules::{Attempt, AttemptAction, AttemptState, FanOut, Tone, fan_out_of, prompt_of, slot};

/// The canon mark for an attempt's state. A discarded attempt reads as stopped; its word says which.
fn mark_of(state: AttemptState) -> Mark {
    match state {
        AttemptState::Running => Mark::Running,
        AttemptState::NeedsYou => Mark::Needs,
        AttemptState::Done => Mark::Done,
        AttemptState::Failed => Mark::Failed,
        AttemptState::Stopped | AttemptState::Discarded => Mark::Stopped,
    }
}

/// The palette token for a word's tone. The tones are `rules.rs`'s; `waiting()` and `working()` are the text-safe
/// tones of the status hues, since the status marks themselves are too light to read as text on a light surface.
fn tone_color(tone: Tone, palette: Palette) -> Hsla {
    match tone {
        Tone::Passed => palette.live,
        Tone::Failed => palette.destructive,
        Tone::Stale => palette.waiting(),
        Tone::Checking => palette.working(),
        Tone::Quiet => palette.text_2(),
        Tone::Faint => palette.text_3(),
    }
}

/// The subsessions session `parent` started, as the app last read them.
fn own_subsessions<'a>(workspace: &'a Workspace, parent: &str) -> Vec<&'a ThreadSummary> {
    workspace
        .projects
        .iter()
        .flat_map(|project| &project.sessions)
        .chain(&workspace.code_list.archived)
        .filter_map(|session| session.linked.as_deref())
        .filter(|session| session.parent_thread_id.as_deref() == Some(parent))
        .collect()
}

/// Where the transcript row of tool call `call` sits among a fan-out: the compare card, folded into it, or None (its
/// own subsession card, `subsession_card.rs`). Only a `start_session` row that started a session of a fan-out is
/// either, so a fan-out shows one compare card in place of its attempts' cards.
pub(super) fn compare_slot(workspace: &Workspace, call: &ToolCall, cx: &mut App) -> Option<CompareSlot> {
    let View::Code(view) = &workspace.view else {
        return None;
    };
    let child = call.output.as_ref()?.subsession.as_deref()?;
    let sessions = own_subsessions(workspace, &view.id);
    // The attempts' results, as the subsession cards read them when the blocks came in; their prompts, from the
    // `start_session` rows that started them.
    let prompt = |id: &str| start_prompt(&view.blocks, id);
    let fan_out = fan_out_of(&view.id, child, &sessions, view.subsessions.results(), prompt);
    // With verified fan-out on, Nexus's verdict replaces the agent's Tests line, and the header may offer Check all.
    let fan_out = if crate::services::config::verify_fan_out_enabled() {
        let checks = &view.subsessions.checks;
        let command = workspace.code_session().and_then(|session| {
            // Read the project's commands once, as the top bar's menu does (`commands_menu.rs`).
            crate::project_commands::load(&session.project_id, cx);
            nexus_workbench::scripts::check_command(&crate::project_commands::of(&session.project_id, cx))
                .map(|script| script.id.clone())
        });
        fan_out.map(|fan_out| {
            fan_out
                .with_checks(&checks.states)
                .with_check_command(command)
                .with_asking(checks.asking.as_ref())
        })
    } else {
        fan_out
    };
    slot(fan_out, child)
}

/// What the `start_session` call that started subsession `id` asked, among the transcript's `blocks`.
fn start_prompt(blocks: &[Block], id: &str) -> Option<String> {
    blocks.iter().find_map(|block| match block.inner() {
        Block::Tool { call, .. } if call.output.as_ref()?.subsession.as_deref() == Some(id) => {
            prompt_of(&call.input).map(str::to_string)
        }
        _ => None,
    })
}

/// The compare card for `fan_out`. Its actions go to the window (`subsession_merge.rs`).
pub(super) fn render_compare_card(fan_out: &FanOut, palette: Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let stoppable = fan_out.stoppable();
    let checkable = fan_out.checkable();
    let check_command = fan_out.check_command.clone();
    let in_flight = fan_out.in_flight();
    let idle = in_flight.is_empty();
    let now = crate::code::now_ms();
    let header = h_flex()
        .w_full()
        .gap(px(8.))
        .pb(px(4.))
        .px(px(8.))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_size(px(13.))
                .text_color(palette.foreground)
                .child(fan_out.header()),
        )
        // While a check waits or runs, Check all gives way to Stop checks. Both show only with verified fan-out on.
        .when(!idle, |line| {
            line.child(
                ui::ghost_button(("compare-stop-checks", fan_out.group_key()), "Stop checks", palette).on_click(
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        checks::stop_checks(this, in_flight.clone(), cx);
                    }),
                ),
            )
        })
        // Check all needs a command the project marked as its check (`FanOut::check_command`).
        .when_some(
            check_command.filter(|_| idle && !checkable.is_empty()),
            |line, script| {
                line.child(
                    ui::button(("compare-check-all", fan_out.group_key()), "Check all", palette).on_click(cx.listener(
                        move |this, _, _, cx| {
                            cx.stop_propagation();
                            checks::check_attempts(this, checkable.clone(), script.clone(), cx);
                        },
                    )),
                )
            },
        )
        .when(!stoppable.is_empty(), |line| {
            line.child(
                ui::ghost_button(("compare-stop-all", fan_out.group_key()), "Stop all", palette).on_click(cx.listener(
                    move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.stop_subsessions(stoppable.clone(), cx);
                    },
                )),
            )
        });
    let rows = fan_out
        .attempts
        .iter()
        .enumerate()
        .map(|(ix, attempt)| attempt_row(fan_out.group_key(), ix, attempt, now, palette, cx));
    v_flex()
        .id(("compare-card", fan_out.group_key()))
        .w_full()
        .gap(px(2.))
        .p(px(8.))
        .rounded(px(10.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.raised)
        .child(header)
        .children(rows)
        .into_any_element()
}

/// One attempt: mark, agent, model and state; its summary; its numbers; its actions.
fn attempt_row(
    group: u64,
    ix: usize,
    attempt: &Attempt,
    now: i64,
    palette: Palette,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let key = group.wrapping_mul(31).wrapping_add(ix as u64);
    let (word, tone) = attempt.head_word(now);
    let head = h_flex()
        .w_full()
        .gap(px(8.))
        .text_size(px(12.5))
        .child(super::crew_line::mark_view(mark_of(attempt.state), palette))
        .child(
            div()
                .flex_none()
                .text_color(palette.foreground)
                .child(super::code_dock::agent_name(attempt.agent)),
        )
        .children(attempt.model.as_deref().map(|model| {
            div()
                .flex_none()
                .truncate()
                .text_color(palette.text_2())
                .child(crate::code::model_label(model))
        }))
        .children(attempt.judge_pick().map(|pick| recommended_badge(key, pick, palette)))
        .child(div().flex_1())
        .child(div().flex_none().text_color(tone_color(tone, palette)).child(word));
    let line = |text: String, mono: bool| {
        div()
            .w_full()
            .pl(px(24.))
            .truncate()
            .text_size(px(if mono { 11.5 } else { 12.5 }))
            .text_color(if mono { palette.text_3() } else { palette.text_2() })
            .when(mono, |line| line.font_family("monospace"))
            .child(text)
    };
    let actions: Vec<_> = attempt
        .actions()
        .into_iter()
        .map(|action| {
            let id = attempt.id.clone();
            let element_id = |name: &'static str| ElementId::NamedInteger(name.into(), key);
            match action {
                AttemptAction::Keep => ui::button(element_id("compare-keep"), "Keep this one", palette).on_click(
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        checks::keep_attempt(this, id.clone(), cx);
                    }),
                ),
                AttemptAction::Diff => ui::ghost_button(element_id("compare-diff"), "Diff", palette).on_click(
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.review_subsession_diff(id.clone(), window, cx);
                    }),
                ),
                // #778: switch to open_subsession_beside
                AttemptAction::Open => ui::ghost_button(element_id("compare-open"), "Open \u{2197}", palette).on_click(
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.open_code(&id, window, cx);
                    }),
                ),
            }
        })
        .collect();
    v_flex()
        .id(ElementId::NamedInteger("compare-attempt".into(), key))
        .w_full()
        .gap(px(2.))
        .px(px(8.))
        .py(px(6.))
        .rounded(px(8.))
        .hover(|style| style.bg(palette.hover))
        .child(head)
        .children(attempt.summary.clone().map(|summary| line(summary, false)))
        .children(attempt.stat_line().map(|stat| line(stat, true)))
        .when(!actions.is_empty() && attempt.asking.is_none(), |row| {
            row.child(h_flex().pl(px(24.)).pt(px(2.)).gap(px(6.)).children(actions))
        })
        .children(
            attempt
                .asking
                .map(|reason| keep_question_row(&attempt.id, key, reason, palette, cx)),
        )
        .into_any_element()
}

/// The judge's pick on its attempt: a monochrome badge beside the model, with the judge's reason in its tooltip.
fn recommended_badge(key: u64, pick: &JudgePick, palette: Palette) -> AnyElement {
    ui::badge(format!("Recommended by {}", pick.judge), palette)
        .id(ElementId::NamedInteger("compare-recommended".into(), key))
        .tip_status(format!("Recommended by {}: {}", pick.judge, pick.reason))
        .into_any_element()
}

/// The row's question when "Keep this one" has no fresh pass behind it: why, then Keep anyway and Cancel, in the
/// place of the row's buttons (the pattern of a revoke's confirm, `api_keys_view.rs`).
fn keep_question_row(id: &str, key: u64, reason: Reason, palette: Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let element_id = |name: &'static str| ElementId::NamedInteger(name.into(), key);
    let (keep, cancel) = (id.to_string(), id.to_string());
    h_flex()
        .pl(px(24.))
        .pt(px(2.))
        .gap(px(6.))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_size(px(12.5))
                .text_color(palette.text_2())
                .child(format!("{} \u{00b7}", rules::keep_question(reason))),
        )
        .child(
            ui::button(element_id("compare-keep-anyway"), "Keep anyway", palette).on_click(cx.listener(
                move |this, _, _, cx| {
                    cx.stop_propagation();
                    checks::answer_keep(this, keep.clone(), true, cx);
                },
            )),
        )
        .child(
            ui::ghost_button(element_id("compare-keep-cancel"), "Cancel", palette).on_click(cx.listener(
                move |this, _, _, cx| {
                    cx.stop_propagation();
                    checks::answer_keep(this, cancel.clone(), false, cx);
                },
            )),
        )
        .into_any_element()
}

impl FanOut {
    /// A number for its elements' ids, from its group.
    fn group_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.group.hash(&mut hasher);
        hasher.finish()
    }
}
