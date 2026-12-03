//! The group card over a lead's sub-agents in the transcript (canon "Transcript: sub-agents"): a summary line, then
//! rows of 36 px with mark, name, model, branch, now-line and time. Four rows show, then "+N more · Open Background
//! tasks". Below 560 px the branch column goes. State is shape, not hue: only a failed mark is red.
//! What the words say and how many rows show is `code::subagents`'s.

use std::time::{SystemTime, UNIX_EPOCH};

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::{Workspace, glyph};
use crate::code::{AgentRow, Block, Mark, NARROW_BELOW, group_split, group_summary, more_line};
use crate::palette::Palette;

/// A mark of the canon's: a turning arc for running, a filled dot for needs you, an open circle for queued, a check
/// for done, a square for stopped, a red cross for failed. Only the cross wears a colour of its own.
pub(in crate::workspace) fn mark_view(mark: Mark, palette: Palette) -> AnyElement {
    let ring = |color: Hsla| div().size(px(10.)).rounded_full().border(px(1.5)).border_color(color);
    let frame = div().size(px(16.)).flex_none().flex().items_center().justify_center();
    match mark {
        // It turns as the sidebar's running mark does, on the app-wide clock, so every running row turns together.
        Mark::Running => glyph(Lucide::LoaderCircle, palette.text_2())
            .with_animation(
                "agent-running-mark",
                Animation::new(super::super::sidebar_marks::SPINNER_TURN)
                    .repeat_synced()
                    .with_max_fps(crate::motion::LOOP_FPS),
                |icon, delta| icon.transform(Transformation::rotate(percentage(delta))),
            )
            .into_any_element(),
        Mark::Needs => frame
            .child(div().size(px(8.)).rounded_full().bg(palette.status_waiting))
            .into_any_element(),
        Mark::Idle => frame.child(ring(palette.text_2())).into_any_element(),
        Mark::Done => glyph(Lucide::Check, palette.text_2()).into_any_element(),
        Mark::Stopped => frame
            .child(
                div()
                    .size(px(9.))
                    .rounded(px(2.))
                    .border(px(1.5))
                    .border_color(palette.text_2()),
            )
            .into_any_element(),
        Mark::Failed => glyph(Lucide::X, palette.status_failed).into_any_element(),
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64)
}

/// The sub-agents the lead started, in the order they started: the rows the card lists.
pub(in crate::workspace) fn group_rows(blocks: &[Block]) -> Vec<&AgentRow> {
    blocks
        .iter()
        .filter_map(|block| match block {
            Block::Agent(row) => Some(row.as_ref()),
            _ => None,
        })
        .collect()
}

impl Workspace {
    /// The card for a lead's sub-agents; None for fewer than two (a lone agent is just its row).
    /// `width` is the chat column's: under 560 px the rows drop the branch column.
    pub(in crate::workspace) fn render_agent_group(
        &self,
        blocks: &[Block],
        width: f32,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let rows = group_rows(blocks);
        if rows.len() < 2 {
            return None;
        }
        let narrow = width < NARROW_BELOW;
        let (shown, more) = group_split(rows.len());
        let now = now_ms();
        let body = rows.iter().take(shown).enumerate().map(|(ix, row)| {
            let call = row.call_id.clone();
            let name = if row.title.is_empty() {
                "Sub-agent"
            } else {
                row.title.as_str()
            };
            let faint = |text: String, w: f32| {
                div()
                    .w(px(w))
                    .flex_none()
                    .truncate()
                    .font_family("monospace")
                    .text_size(px(11.5))
                    .text_color(palette.text_3())
                    .child(text)
            };
            h_flex()
                .id(("agent-group-row", ix))
                .w_full()
                .h(px(36.))
                .gap(px(8.))
                .px(px(8.))
                .rounded(px(8.))
                .text_size(px(12.5))
                .cursor_pointer()
                .hover(|style| style.bg(palette.hover))
                .child(mark_view(row.mark(), palette))
                .child(
                    div()
                        .w(px(if narrow { 150. } else { 170. }))
                        .flex_none()
                        .truncate()
                        .text_color(palette.foreground)
                        .child(name.to_string()),
                )
                .child(
                    div()
                        .w(px(if narrow { 96. } else { 104. }))
                        .flex_none()
                        .truncate()
                        .text_color(palette.text_2())
                        .child(row.model.clone().unwrap_or_default()),
                )
                .when(!narrow, |line| {
                    line.child(faint(row.branch.clone().unwrap_or_default(), 150.))
                })
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_color(palette.text_2())
                        .child(row.now_line()),
                )
                .child(faint(row.time_label(now).unwrap_or_else(|| "–".into()), 32.).text_right())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.inspect_subagent(call.clone(), window, cx);
                }))
        });
        Some(
            v_flex()
                .id("agent-group")
                .w_full()
                .gap(px(2.))
                .p(px(8.))
                .rounded(px(10.))
                .border_1()
                .border_color(palette.border)
                .bg(palette.raised)
                .child(
                    div()
                        .pb(px(4.))
                        .px(px(8.))
                        .text_size(px(13.))
                        .text_color(palette.foreground)
                        .child(group_summary(&rows)),
                )
                .children(body)
                .when(more > 0, |card| {
                    card.child(
                        div()
                            .id("agent-group-more")
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(px(8.))
                            .text_size(px(12.5))
                            .text_color(palette.text_3())
                            .cursor_pointer()
                            .hover(|style| style.bg(palette.hover))
                            .child(more_line(more))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.pick_tool(super::super::side_pane::Tool::Agents, window, cx);
                            })),
                    )
                })
                .into_any_element(),
        )
    }
}
