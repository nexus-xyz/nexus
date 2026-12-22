//! Pure state, rules, preview cache, and floating picker view for "Compare models".
//!
//! Kept free of `impl Workspace` (per `apps/desktop/ARCHITECTURE.md`): all window mutations live in
//! `workspace/subsession_merge.rs`, and feature state lives on `CodeSessionState::compare`.

use std::collections::{HashMap, HashSet};

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_workbench::event::{Effort, SessionAgent, ThreadStatus, Via};
use nexus_workbench::linked::compare::{
    CompareAttemptSpec, CompareParent, FEATURE as COMPARE_FEATURE, MAX_ATTEMPTS, MIN_ATTEMPTS,
};
use nexus_workbench::linked::merge::{CHECKED_KEEP_FEATURE, MergePreview};

use super::overlay::OverlaySlot;
use crate::code_run::Payer;
use crate::pages::ui;
use crate::palette::Palette;
use crate::tokens::radius;
use crate::ui::glass::FloatingGround as _;
use crate::ui::tooltip::Tip as _;
use crate::workspace::{Workspace, glyph};

/// Whether a host supports person-started comparisons (`wb_subsession_compare`, `wb_subsession_discard_group`).
pub(in crate::workspace) fn compare_supported(machine: Option<&str>) -> bool {
    machine.is_none_or(|machine| crate::machines::get().has_feature(machine, COMPARE_FEATURE))
}

/// Whether a host supports checked keep, merge preview, and undo keep.
pub(in crate::workspace) fn checked_keep_supported(machine: Option<&str>) -> bool {
    machine.is_none_or(|machine| crate::machines::get().has_feature(machine, CHECKED_KEEP_FEATURE))
}

/// Payer label shown next to a picked row, reusing the app's standard billing words.
pub(in crate::workspace) fn payer_label(agent: SessionAgent, parent_via: Via, org: &str) -> String {
    match nexus_workbench::linked::child_via(agent, parent_via) {
        Via::Subscription => crate::workspace::new_code::plan_payer_label(agent),
        Via::Nexus => {
            crate::workspace::new_code::payer_name(Payer::Credits, agent, org).unwrap_or_else(|| "Team budget".into())
        }
    }
}

/// One selectable `(agent, model)` row inside the Compare picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::workspace) struct ComparePickerRow {
    pub(in crate::workspace) agent: SessionAgent,
    pub(in crate::workspace) model: Option<String>,
    pub(in crate::workspace) agent_label: String,
    pub(in crate::workspace) model_label: String,
    pub(in crate::workspace) payer: String,
    pub(in crate::workspace) disabled_reason: Option<String>,
    pub(in crate::workspace) count: usize,
    pub(super) levels: Vec<(Effort, &'static str)>,
    pub(super) efforts: [Option<Effort>; MAX_ATTEMPTS],
}

/// State held inside `Overlay::ComparePicker` so `Esc` closes it through the standard overlay path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::workspace) struct ComparePickerState {
    pub(super) new_parent: Option<CompareParent>,
    pub(in crate::workspace) parent_id: String,
    pub(in crate::workspace) prompt: String,
    pub(in crate::workspace) from_composer: bool,
    pub(in crate::workspace) rows: Vec<ComparePickerRow>,
    pub(in crate::workspace) ready: bool,
    pub(in crate::workspace) launching: bool,
    pub(in crate::workspace) error: Option<String>,
    pub(in crate::workspace) request_id: String,
}

pub(super) fn valid_attempt(agent: SessionAgent, model: Option<&str>) -> bool {
    nexus_workbench::local_acp::require_builtin(agent).is_ok() && !nexus_client::agents::is_auto_name(model)
}

impl ComparePickerState {
    pub(super) fn matches_launch(&self, parent: &str, request: &str) -> bool {
        self.launching && self.parent_id == parent && self.request_id == request
    }

    pub(super) fn apply_catalog(&mut self, mut rows: Vec<ComparePickerRow>, ready: bool, error: Option<String>) {
        if self.launching {
            return;
        }
        if ready {
            let picks: HashMap<_, _> = self
                .rows
                .iter()
                .filter(|r| r.count > 0)
                .map(|r| ((r.agent, r.model.as_deref()), r))
                .collect();
            for row in &mut rows {
                if row.disabled_reason.is_none()
                    && valid_attempt(row.agent, row.model.as_deref())
                    && let Some(old) = picks.get(&(row.agent, row.model.as_deref()))
                {
                    row.count = old.count;
                    row.efforts = old
                        .efforts
                        .map(|pick| pick.filter(|level| row.levels.iter().any(|(e, _)| e == level)));
                }
            }
            self.rows = rows;
        }
        if !ready || !self.ready {
            self.error = error;
        }
        self.ready = ready;
    }

    pub(in crate::workspace) fn new(
        parent_id: String,
        prompt: String,
        from_composer: bool,
        rows: Vec<ComparePickerRow>,
        ready: bool,
    ) -> Self {
        Self {
            new_parent: None,
            parent_id,
            prompt,
            from_composer,
            rows,
            ready,
            launching: false,
            error: None,
            request_id: uuid::Uuid::new_v4().simple().to_string(),
        }
    }

    #[cfg(test)]
    pub(in crate::workspace) fn sample() -> Self {
        Self::new("t_parent".into(), "Compare plans".into(), true, Vec::new(), true)
    }

    pub(in crate::workspace) fn total(&self) -> usize {
        self.rows.iter().map(|row| row.count).sum()
    }

    pub(in crate::workspace) fn can_increment(&self, ix: usize) -> bool {
        !self.launching
            && self.total() < MAX_ATTEMPTS
            && self.ready
            && self
                .rows
                .get(ix)
                .is_some_and(|row| row.disabled_reason.is_none() && valid_attempt(row.agent, row.model.as_deref()))
    }

    pub(in crate::workspace) fn can_decrement(&self, ix: usize) -> bool {
        !self.launching && self.rows.get(ix).is_some_and(|row| row.count > 0)
    }

    pub(in crate::workspace) fn increment(&mut self, ix: usize) {
        if self.can_increment(ix) {
            self.rows[ix].count += 1;
            self.error = None;
        }
    }

    pub(in crate::workspace) fn decrement(&mut self, ix: usize) {
        if self.can_decrement(ix) {
            let row = &mut self.rows[ix];
            row.count -= 1;
            row.efforts[row.count] = None;
            self.error = None;
        }
    }

    pub(super) fn set_effort(&mut self, ix: usize, slot: usize, level: Option<Effort>) {
        if let Some(row) = self.rows.get_mut(ix)
            && self.ready
            && !self.launching
            && slot < row.count
            && level.is_none_or(|e| row.levels.iter().any(|(l, _)| *l == e))
        {
            row.efforts[slot] = level;
            self.error = None;
        }
    }

    pub(in crate::workspace) fn toggle(&mut self, ix: usize) {
        if self.rows.get(ix).is_some_and(|row| row.count > 0) {
            self.decrement(ix);
        } else {
            self.increment(ix);
        }
    }

    pub(in crate::workspace) fn can_submit(&self) -> bool {
        self.ready
            && !self.launching
            && (MIN_ATTEMPTS..=MAX_ATTEMPTS).contains(&self.total())
            && self.specs().len() == self.total()
    }

    pub(in crate::workspace) fn specs(&self) -> Vec<CompareAttemptSpec> {
        let mut specs = Vec::with_capacity(self.total());
        for row in &self.rows {
            if row.disabled_reason.is_some() || !valid_attempt(row.agent, row.model.as_deref()) {
                continue;
            }
            for &effort in row.efforts.iter().take(row.count) {
                specs.push(CompareAttemptSpec {
                    agent: row.agent,
                    model: row.model.clone(),
                    effort,
                });
            }
        }
        specs
    }

    pub(super) fn payload(&self) -> serde_json::Value {
        let mut payload = serde_json::json!({
            "prompt": self.prompt,
            "attempts": self.specs(),
            "requestId": self.request_id,
        });
        if let Some(parent) = &self.new_parent {
            payload["newParent"] = serde_json::json!(parent);
        } else {
            payload["threadId"] = serde_json::json!(self.parent_id);
        }
        payload
    }

    pub(in crate::workspace) fn footer_label(&self) -> String {
        match self.total() {
            0 => format!("Pick {MIN_ATTEMPTS} to {MAX_ATTEMPTS} models"),
            1 => "Pick 1 more to compare".into(),
            n => format!("Starts {n} isolated worktrees"),
        }
    }

    pub(in crate::workspace) fn submit_label(&self) -> String {
        if self.launching {
            "Starting…".into()
        } else if self.total() >= MIN_ATTEMPTS {
            format!("Compare {}", self.total())
        } else {
            "Compare".into()
        }
    }
}

/// Revision fingerprint for a cached `wb_subsession_merge_preview` answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::workspace) struct PreviewKey {
    pub(in crate::workspace) parent_updated_at: i64,
    pub(in crate::workspace) parent_last_seq: i64,
    pub(in crate::workspace) parent_dormant: bool,
    pub(in crate::workspace) child_updated_at: i64,
    pub(in crate::workspace) child_status: ThreadStatus,
    pub(in crate::workspace) child_dormant: bool,
    pub(in crate::workspace) active_keep_count: usize,
    pub(in crate::workspace) generation: u64,
}

/// Current state of one attempt's merge preview request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::workspace) enum PreviewLoad {
    Loading,
    Ready(MergePreview),
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PreviewEntry {
    key: PreviewKey,
    load: PreviewLoad,
}

/// Keyed async cache for merge previews: avoids duplicate fetches when nothing changed and drops stale replies.
#[derive(Debug, Default)]
pub(in crate::workspace) struct PreviewCache {
    entries: HashMap<String, PreviewEntry>,
    generation: u64,
}

impl PreviewCache {
    pub(in crate::workspace) fn generation(&self) -> u64 {
        self.generation
    }

    pub(in crate::workspace) fn get(&self, child_id: &str) -> Option<&PreviewLoad> {
        self.entries.get(child_id).map(|entry| &entry.load)
    }

    /// Marks `child_id` as loading for `key`. Returns `false` if a fetch or result for `key` already exists.
    pub(in crate::workspace) fn begin(&mut self, child_id: &str, key: PreviewKey) -> bool {
        if self.entries.get(child_id).is_some_and(|entry| entry.key == key) {
            return false;
        }
        self.entries.insert(
            child_id.to_string(),
            PreviewEntry {
                key,
                load: PreviewLoad::Loading,
            },
        );
        true
    }

    /// Applies a finished preview only when `key` still matches the latest request for `child_id`.
    pub(in crate::workspace) fn finish(
        &mut self,
        child_id: &str,
        key: &PreviewKey,
        result: Result<MergePreview, String>,
    ) -> bool {
        let Some(entry) = self.entries.get_mut(child_id) else {
            return false;
        };
        if &entry.key != key {
            return false;
        }
        entry.load = match result {
            Ok(preview) => PreviewLoad::Ready(preview),
            Err(error) => PreviewLoad::Failed(error),
        };
        true
    }

    pub(in crate::workspace) fn invalidate_all(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.entries.clear();
    }

    pub(in crate::workspace) fn retain_only(&mut self, keep: &HashSet<String>) {
        self.entries.retain(|id, _| keep.contains(id));
    }
}

/// Attempt diff shown in the right-hand Changes side pane while keeping the parent session open on the left.
/// Replacing this value drops the previous `Changes` entity, cancelling its in-flight diff load (`Changes::_load`).
pub(in crate::workspace) struct SelectedDiff {
    pub(in crate::workspace) path: String,
    pub(in crate::workspace) branch: String,
    pub(in crate::workspace) machine: Option<String>,
    pub(in crate::workspace) parent_id: String,
    pub(in crate::workspace) child_id: String,
    pub(in crate::workspace) label: String,
    pub(in crate::workspace) changes: Entity<crate::side::changes::Changes>,
    pub(in crate::workspace) _sub: Subscription,
}

/// Window-scoped compare UI state stored on `CodeSessionState` (no fields added to `Workspace`).
#[derive(Default)]
pub(in crate::workspace) struct CompareState {
    pub(super) cards: Option<super::compare_card::CardIndex>,
    pub(in crate::workspace) previews: PreviewCache,
    /// Active checked keep by `group_id -> child_id`.
    pub(in crate::workspace) keeping: HashMap<String, String>,
    /// Inline "Commit N uncommitted files and merge?" prompt by `group_id -> child_id`.
    pub(in crate::workspace) confirm_commit: HashMap<String, String>,
    /// Groups currently running `wb_subsession_keep_undo`.
    pub(in crate::workspace) undoing: HashSet<String>,
    /// Groups currently running `wb_subsession_discard_group`.
    pub(in crate::workspace) discarding: HashSet<String>,
    /// Last measured layout fingerprint per Compare card row index in `drawn_thread`.
    pub(in crate::workspace) drawn: HashMap<usize, u64>,
    pub(in crate::workspace) drawn_thread: Option<String>,
    /// Subsession attempt diff currently displayed inside the parent's Changes side pane.
    pub(in crate::workspace) selected_diff: Option<SelectedDiff>,
}

impl CompareState {
    pub(in crate::workspace) fn active_diff_for(&self, parent_id: &str) -> Option<&SelectedDiff> {
        self.selected_diff
            .as_ref()
            .filter(|selected| selected.parent_id == parent_id)
    }
}

/// Renders the selected attempt's `Changes` view beneath a compact header bar with a return button.
pub(in crate::workspace) fn render_selected_diff(
    selected: &SelectedDiff,
    palette: Palette,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let header = h_flex()
        .id("compare-diff-header")
        .flex_none()
        .h(px(36.))
        .px(px(12.))
        .gap(px(8.))
        .items_center()
        .border_b_1()
        .border_color(palette.border)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.foreground)
                .child(selected.label.clone()),
        )
        .child(
            ui::ghost_button("compare-diff-back", "Back to session", palette)
                .flex_none()
                .on_click(cx.listener(|this, _, window, cx| this.clear_selected_compare_diff(window, cx))),
        );
    v_flex()
        .size_full()
        .min_h(px(0.))
        .child(header)
        .child(div().flex_1().min_h(px(0.)).w_full().child(selected.changes.clone()))
        .into_any_element()
}

/// Renders the floating Compare models picker over a window scrim.
pub(in crate::workspace) fn render_picker(
    state: &ComparePickerState,
    palette: Palette,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let prompt_preview = state.prompt.lines().next().unwrap_or("").trim().to_string();
    let header = v_flex()
        .gap(px(4.))
        .pb(px(10.))
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.foreground)
                        .child("Compare models"),
                )
                .child(
                    div()
                        .id("compare-picker-close")
                        .size(px(24.))
                        .rounded(px(radius::CONTROL))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .aria_label("Close")
                        .hover(|style| style.bg(palette.hover))
                        .child(glyph(Lucide::X, palette.icon))
                        .on_click(cx.listener(|this, _, _, cx| this.close_compare_picker(cx))),
                ),
        )
        .when(!prompt_preview.is_empty(), |col| {
            col.child(
                div()
                    .truncate()
                    .text_size(px(12.5))
                    .text_color(palette.text_2())
                    .child(prompt_preview),
            )
        })
        .child(div().text_size(px(11.5)).text_color(palette.text_3()).child(
            if state.new_parent.is_some() {
                "Keep applies to the project’s checked-out branch. Each attempt gets its own worktree. Commit or stash tracked edits first."
            } else {
            "Starts from this branch\u{2019}s HEAD. Commit or stash tracked edits first; untracked files \
                     aren\u{2019}t copied." },
        ));

    let body: AnyElement = if !state.ready {
        if state.error.is_some() {
            ui::button("compare-retry", "Retry model discovery", palette)
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.retry_compare_picker(cx);
                }))
                .into_any_element()
        } else {
            div()
                .py(px(20.))
                .text_size(px(12.5))
                .text_color(palette.text_3())
                .child("Loading available models…")
                .into_any_element()
        }
    } else if state.rows.is_empty() {
        div()
            .py(px(20.))
            .text_size(px(12.5))
            .text_color(palette.text_3())
            .child("No built-in models are available on this host.")
            .into_any_element()
    } else {
        v_flex()
            .id("compare-picker-list")
            .max_h(px(300.))
            .overflow_y_scroll()
            .gap(px(2.))
            .children(state.rows.iter().enumerate().map(|(ix, row)| {
                let disabled = row.disabled_reason.is_some();
                let selected = row.count > 0;
                let can_dec = state.can_decrement(ix);
                let can_inc = state.can_increment(ix);
                let disabled_tip = row.disabled_reason.clone();
                let dec = div()
                    .id(("compare-dec", ix as u64))
                    .size(px(24.))
                    .rounded(px(radius::CONTROL))
                    .flex()
                    .items_center()
                    .justify_center()
                    .border_1()
                    .border_color(palette.border)
                    .child(glyph(Lucide::Minus, palette.icon).size(px(12.)))
                    .when(can_dec, |el| {
                        el.cursor_pointer()
                            .aria_label(format!("Remove one {}", row.model_label))
                            .hover(|style| style.bg(palette.hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.step_compare_picker(ix, -1, cx);
                            }))
                    })
                    .when(!can_dec, |el| el.opacity(0.35));
                let inc = div()
                    .id(("compare-inc", ix as u64))
                    .size(px(24.))
                    .rounded(px(radius::CONTROL))
                    .flex()
                    .items_center()
                    .justify_center()
                    .border_1()
                    .border_color(palette.border)
                    .child(glyph(Lucide::Plus, palette.icon).size(px(12.)))
                    .when(can_inc, |el| {
                        el.cursor_pointer()
                            .aria_label(format!("Add one {}", row.model_label))
                            .hover(|style| style.bg(palette.hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.step_compare_picker(ix, 1, cx);
                            }))
                    })
                    .when(!can_inc, |el| {
                        el.opacity(0.35)
                            .when(state.total() >= MAX_ATTEMPTS && !disabled && !state.launching, |el| {
                                el.tip_disabled(format!("Maximum {MAX_ATTEMPTS} attempts per comparison"))
                            })
                    });
                let line = h_flex()
                    .id(("compare-row", ix as u64))
                    .w_full()
                    .px(px(8.))
                    .py(px(6.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(px(radius::CONTROL))
                    .when(selected, |el| el.bg(palette.selected))
                    .when(!disabled && !state.launching, |el| {
                        el.cursor_pointer()
                            .hover(|style| style.bg(palette.menu_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_compare_picker_row(ix, cx);
                            }))
                    })
                    .when(disabled, |el| {
                        el.opacity(0.5)
                            .when_some(disabled_tip, |el, reason| el.tip_disabled(reason))
                    })
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .flex_none()
                                            .text_size(px(13.))
                                            .text_color(palette.foreground)
                                            .child(row.agent_label.clone()),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(12.5))
                                            .text_color(palette.text_2())
                                            .child(row.model_label.clone()),
                                    ),
                            )
                            .child(
                                div().text_size(px(11.5)).text_color(palette.text_3()).child(
                                    row.disabled_reason
                                        .as_ref()
                                        .map_or_else(|| row.payer.clone(), Clone::clone),
                                ),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_none()
                            .gap(px(6.))
                            .items_center()
                            .child(dec)
                            .child(
                                div()
                                    .w(px(16.))
                                    .text_center()
                                    .text_size(px(12.5))
                                    .text_color(if selected { palette.foreground } else { palette.text_3() })
                                    .child(row.count.to_string()),
                            )
                            .child(inc),
                    );
                v_flex()
                    .w_full()
                    .flex_none()
                    .child(line)
                    .when(!row.levels.is_empty(), |col| {
                        col.children((0..row.count).map(|slot| effort_row(ix, slot, row, state.launching, palette, cx)))
                    })
            }))
            .into_any_element()
    };

    let can_submit = state.can_submit();
    let submit_disabled_tip = if state.launching {
        None
    } else if state.total() < MIN_ATTEMPTS {
        Some(format!("Pick at least {MIN_ATTEMPTS} attempts"))
    } else {
        None
    };
    let submit = ui::primary_button("compare-picker-submit", state.submit_label(), palette)
        .when(can_submit, |btn| {
            btn.on_click(cx.listener(|this, _, window, cx| this.submit_compare_picker(window, cx)))
        })
        .when(!can_submit, |btn| {
            btn.opacity(0.45)
                .cursor_default()
                .when_some(submit_disabled_tip, |btn, tip| btn.tip_disabled(tip))
        });

    let footer = h_flex()
        .pt(px(12.))
        .mt(px(8.))
        .border_t_1()
        .border_color(palette.border)
        .items_center()
        .justify_between()
        .gap(px(8.))
        .child(
            div()
                .text_size(px(12.))
                .text_color(palette.text_3())
                .child(state.footer_label()),
        )
        .child(
            h_flex()
                .gap(px(6.))
                .child(
                    ui::ghost_button("compare-picker-cancel", "Cancel", palette)
                        .on_click(cx.listener(|this, _, _, cx| this.close_compare_picker(cx))),
                )
                .child(submit),
        );

    deferred(
        div()
            .id("compare-picker-backdrop")
            .absolute()
            .inset_0()
            .bg(palette.scrim)
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.close_compare_picker(cx)),
            )
            .child(
                v_flex()
                    .id("compare-picker-dialog")
                    .w(px(460.))
                    .max_w(relative(0.92))
                    .p(px(16.))
                    .rounded(px(radius::MODAL))
                    .floating_ground(radius::MODAL, palette.pop, true, &palette)
                    .shadow(palette.pop_shadow(palette.border))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(header)
                    .child(body)
                    .when_some(state.error.clone(), |col, error| {
                        col.child(
                            div()
                                .pt(px(8.))
                                .text_size(px(12.))
                                .text_color(palette.destructive)
                                .child(error),
                        )
                    })
                    .child(footer),
            ),
    )
    .with_priority(3)
    .into_any_element()
}

fn effort_row(
    ix: usize,
    slot: usize,
    row: &ComparePickerRow,
    launching: bool,
    palette: Palette,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let label = if row.count > 1 {
        format!("Effort {}", slot + 1)
    } else {
        "Effort".into()
    };
    h_flex()
        .w_full()
        .flex_wrap()
        .items_center()
        .px(px(8.))
        .pb(px(6.))
        .gap(px(4.))
        .text_size(px(11.5))
        .text_color(palette.text_2())
        .child(label)
        .children(
            std::iter::once((None, "Inherit"))
                .chain(row.levels.iter().map(|&(e, name)| (Some(e), name)))
                .enumerate()
                .map(|(n, (level, name))| {
                    let selected = row.efforts[slot] == level;
                    div()
                        .id(SharedString::from(format!("compare-effort-{ix}-{slot}-{n}")))
                        .rounded(px(radius::CONTROL))
                        .px(px(6.))
                        .py(px(4.))
                        .when(selected, |d| d.bg(palette.selected).text_color(palette.foreground))
                        .when(!launching, |d| {
                            d.cursor_pointer()
                                .hover(|s| s.bg(palette.menu_hover))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if let Some(state) = this.overlay.compare_picker_mut() {
                                        state.set_effort(ix, slot, level);
                                        cx.notify();
                                    }
                                }))
                        })
                        .child(name)
                }),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests;
