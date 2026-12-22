//! The compare card: renders both agent-started fan-outs (`start_session` rows with shared `group_id` and prompt)
//! and person-started comparisons (`Block::Compare`). Pure rules live in `compare_card/rules.rs`; window actions and
//! async calls live in `subsession_merge.rs`.

pub(super) mod rules;

use std::collections::{HashMap, HashSet};

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_models::code_blocks::Block;
use nexus_workbench::event::{CompareKept, CompareStarted, ThreadSummary};

use super::compare_picker::{PreviewLoad, checked_keep_supported, compare_supported};
use super::{View, Workspace};
use crate::code::{Mark, ToolCall};
use crate::pages::ui;
use crate::palette::Palette;
use crate::tokens::radius;
use crate::ui::tooltip::Tip as _;
pub(super) use rules::CompareSlot;
use rules::{
    Attempt, AttemptAction, AttemptState, BadgeTone, FanOut, UndoState, active_keeps_from_blocks,
    apply_preview_results, apply_runtime_state, commit_prompt_text, fan_out_from_started, fan_out_of,
    keep_block_reason, matching_active_keep, preview_badge, slot, uncommitted_files, undo_state,
};

fn mark_of(state: AttemptState) -> Mark {
    match state {
        AttemptState::Running | AttemptState::Keeping => Mark::Running,
        AttemptState::NeedsYou => Mark::Needs,
        AttemptState::Done | AttemptState::Kept => Mark::Done,
        AttemptState::Failed => Mark::Failed,
        AttemptState::Stopped | AttemptState::Discarded | AttemptState::Settled => Mark::Stopped,
    }
}

/// The subsessions session `parent` started, as the app last read them.
pub(super) fn own_subsessions<'a>(workspace: &'a Workspace, parent: &str) -> Vec<&'a ThreadSummary> {
    workspace
        .projects
        .iter()
        .flat_map(|project| &project.sessions)
        .chain(&workspace.code_list.archived)
        .filter_map(|session| session.linked.as_deref())
        .filter(|session| session.parent_thread_id.as_deref() == Some(parent))
        .collect()
}

/// Rebuild once when an overview or transcript arrives. Rendering and preview replies reuse these rows.
#[derive(Debug)]
pub(super) struct CardIndex {
    parent: String,
    seq: i64,
    len: usize,
    rows: Vec<(usize, FanOut)>,
    slots: HashMap<String, usize>,
    groups: HashMap<String, usize>,
    active: Vec<CompareKept>,
}

fn index(ws: &Workspace) -> Option<&CardIndex> {
    let View::Code(view) = &ws.view else { return None };
    ws.code_state
        .compare
        .cards
        .as_ref()
        .filter(|cards| cards.parent == view.id && cards.seq == view.last_seq && cards.len == view.blocks.len())
}

pub(super) fn update_cards(ws: &mut Workspace, cx: &mut Context<Workspace>) {
    ws.code_state.compare.cards = build_index(ws);
    ws.refresh_compare_previews(cx);
    remeasure_changed(ws);
}

/// Where the transcript row of tool call `call` sits among a fan-out: the compare card, folded into it, or None.
pub(super) fn compare_slot(workspace: &Workspace, call: &ToolCall) -> Option<CompareSlot> {
    let View::Code(view) = &workspace.view else {
        return None;
    };
    let child = call.output.as_ref()?.subsession.as_deref()?;
    if let Some(cards) = index(workspace) {
        let (_, card) = cards.rows.get(*cards.slots.get(child)?)?;
        return slot(Some(card.clone()), child);
    }
    let sessions = own_subsessions(workspace, &view.id);
    let prompts = start_prompts(&view.blocks);
    let prompt = |id: &str| prompts.get(id).map(|text| (*text).to_owned());
    slot(
        fan_out_of(&view.id, child, &sessions, view.subsessions.results(), prompt),
        child,
    )
}

fn build_index(workspace: &Workspace) -> Option<CardIndex> {
    let View::Code(view) = &workspace.view else { return None };
    let sessions = own_subsessions(workspace, &view.id);
    let results = view.subsessions.results();
    let prompts = start_prompts(&view.blocks);
    let prompt = |id: &str| prompts.get(id).map(|text| (*text).to_owned());
    let mut cards = Vec::new();
    let mut slots = HashMap::new();
    let mut groups = HashMap::new();
    for (ix, block) in view.blocks.iter().enumerate() {
        match block.inner() {
            Block::Compare(started) => {
                groups.insert(started.group.clone(), cards.len());
                cards.push((ix, fan_out_from_started(started, &sessions, results)));
            }
            Block::Tool { call, error: None, .. } => {
                if let Some(child) = call.output.as_ref().and_then(|o| o.subsession.as_deref())
                    && !slots.contains_key(child)
                    && let Some(CompareSlot::Card(fan_out)) =
                        slot(fan_out_of(&view.id, child, &sessions, results, prompt), child)
                {
                    for member in &fan_out.attempts {
                        slots.insert(member.id.clone(), cards.len());
                    }
                    cards.push((ix, fan_out));
                }
            }
            _ => {}
        }
    }
    Some(CardIndex {
        parent: view.id.clone(),
        seq: view.last_seq,
        len: view.blocks.len(),
        active: active_keeps_from_blocks(&view.blocks),
        rows: cards,
        slots,
        groups,
    })
}

fn visible_fan_out_rows(workspace: &Workspace) -> Vec<(usize, FanOut)> {
    if let Some(cards) = index(workspace) {
        return cards.rows.clone();
    }
    build_index(workspace).map(|cards| cards.rows).unwrap_or_default()
}

/// Collects every compare card currently present in the open Code view's blocks (for preview refreshes).
pub(super) fn visible_fan_outs(workspace: &Workspace) -> Vec<FanOut> {
    visible_fan_out_rows(workspace)
        .into_iter()
        .map(|(_, card)| card)
        .collect()
}

/// Re-measures any Compare card row in the open Code session whose rendered shape changed since it was last measured.
pub(super) fn remeasure_changed(ws: &mut Workspace) -> Vec<usize> {
    let View::Code(view) = &ws.view else {
        ws.code_state.compare.drawn.clear();
        ws.code_state.compare.drawn_thread = None;
        return Vec::new();
    };
    let parent_id = view.id.clone();
    if ws.code_state.compare.drawn_thread.as_deref() != Some(parent_id.as_str()) {
        ws.code_state.compare.drawn.clear();
        ws.code_state.compare.drawn_thread = Some(parent_id.clone());
    }
    let rows = visible_fan_out_rows(ws);
    let machine = ws
        .session_by_id(&parent_id)
        .and_then(|session| session.machine.as_deref());
    let keep_supported = checked_keep_supported(machine);
    let active_keeps = index(ws).map_or_else(|| active_keeps_from_blocks(&view.blocks), |cards| cards.active.clone());

    let mut current: HashSet<usize> = HashSet::with_capacity(rows.len());
    let mut changed: Vec<(usize, u64)> = Vec::new();
    for (ix, mut fan_out) in rows {
        current.insert(ix);
        let fp = card_layout_fingerprint(ws, &mut fan_out, keep_supported, &active_keeps);
        if ws.code_state.compare.drawn.get(&ix) != Some(&fp) {
            changed.push((ix, fp));
        }
    }
    ws.code_state.compare.drawn.retain(|ix, _| current.contains(ix));
    if changed.is_empty() {
        return Vec::new();
    }
    let mut remeasured = Vec::with_capacity(changed.len());
    let View::Code(view) = &mut ws.view else {
        return Vec::new();
    };
    for (ix, fp) in changed {
        ws.code_state.compare.drawn.insert(ix, fp);
        view.list.remeasure_items(ix..ix + 1);
        remeasured.push(ix);
    }
    remeasured
}

fn card_layout_fingerprint(
    workspace: &Workspace,
    fan_out: &mut FanOut,
    keep_supported: bool,
    active_keeps: &[CompareKept],
) -> u64 {
    use std::hash::{Hash, Hasher};

    apply_preview_results(fan_out, |id| workspace.code_state.compare.previews.get(id));
    let keeping_child = workspace
        .code_state
        .compare
        .keeping
        .get(&fan_out.group)
        .map(String::as_str);
    let active_keep = matching_active_keep(fan_out, active_keeps);
    apply_runtime_state(fan_out, keeping_child, active_keep);

    let group_keeping = fan_out.has_keeping();
    let group_has_winner = active_keep.is_some();
    let confirming = workspace
        .code_state
        .compare
        .confirm_commit
        .get(&fan_out.group)
        .map(String::as_str);
    let undoing = workspace.code_state.compare.undoing.contains(&fan_out.group)
        || active_keep.is_some_and(|kept| workspace.code_state.compare.undoing.contains(&kept.child));

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    fan_out.group.hash(&mut hasher);
    fan_out.attempts.len().hash(&mut hasher);
    for attempt in &fan_out.attempts {
        let preview = workspace.code_state.compare.previews.get(&attempt.id);
        let badge = (attempt.state == AttemptState::Done && keep_supported && attempt.branch.is_some())
            .then(|| preview_badge(preview))
            .flatten();
        let confirm = confirming == Some(attempt.id.as_str()) && !group_keeping && uncommitted_files(preview).is_some();
        let has_undo = attempt.state == AttemptState::Kept
            && active_keep
                .filter(|k| k.child == attempt.id)
                .is_some_and(|kept| !matches!(undo_state(kept, preview, undoing), UndoState::Hidden));
        let has_actions = has_undo
            || attempt
                .actions()
                .into_iter()
                .any(|action| !(action == AttemptAction::Keep && group_has_winner));

        attempt.id.hash(&mut hasher);
        attempt.state.hash(&mut hasher);
        attempt.summary.is_some().hash(&mut hasher);
        attempt.stat_line().hash(&mut hasher);
        badge.as_ref().map(|b| b.text.as_str()).hash(&mut hasher);
        confirm.hash(&mut hasher);
        has_actions.hash(&mut hasher);
        has_undo.hash(&mut hasher);
    }
    hasher.finish()
}

fn start_prompts(blocks: &[Block]) -> HashMap<&str, &str> {
    let mut prompts = HashMap::new();
    for block in blocks {
        if let Block::Tool { call, .. } = block.inner()
            && let Some(id) = call.output.as_ref().and_then(|output| output.subsession.as_deref())
            && let Some(task) = rules::prompt_of(&call.input)
        {
            prompts.entry(id).or_insert(task);
        }
    }
    prompts
}

/// Renders a person-started comparison card anchored at `Block::Compare`.
pub(super) fn render_started_compare(
    workspace: &Workspace,
    started: &CompareStarted,
    palette: Palette,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let View::Code(view) = &workspace.view else {
        return div().into_any_element();
    };
    let fan_out = index(workspace)
        .and_then(|cards| cards.rows.get(*cards.groups.get(&started.group)?))
        .map(|(_, card)| card.clone())
        .unwrap_or_else(|| {
            let sessions = own_subsessions(workspace, &view.id);
            fan_out_from_started(started, &sessions, view.subsessions.results())
        });
    if fan_out.attempts.is_empty() {
        return div()
            .w_full()
            .px(px(12.))
            .py(px(10.))
            .rounded(px(radius::CARD))
            .border_1()
            .border_color(palette.border)
            .bg(palette.raised)
            .text_size(px(12.5))
            .text_color(palette.text_3())
            .child(format!("Comparing {} attempts…", started.attempts.len()))
            .into_any_element();
    }
    render_compare_card(workspace, &fan_out, palette, cx)
}

/// The compare card for `fan_out`. Its actions go to `Workspace` (`subsession_merge.rs`).
pub(super) fn render_compare_card(
    workspace: &Workspace,
    fan_out: &FanOut,
    palette: Palette,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let View::Code(view) = &workspace.view else {
        return div().into_any_element();
    };
    let parent_id = view.id.clone();
    let parent = workspace.session_by_id(&parent_id);
    let machine = parent.and_then(|session| session.machine.as_deref());
    let parent_dormant = parent.is_some_and(|session| session.archived || session.settled);
    let keep_supported = checked_keep_supported(machine);
    let can_compare = compare_supported(machine);
    let active_keeps =
        index(workspace).map_or_else(|| active_keeps_from_blocks(&view.blocks), |cards| cards.active.clone());

    let mut fan_out = fan_out.clone();
    apply_preview_results(&mut fan_out, |id| workspace.code_state.compare.previews.get(id));
    let keeping_child = workspace
        .code_state
        .compare
        .keeping
        .get(&fan_out.group)
        .map(String::as_str);
    let active_keep = matching_active_keep(&fan_out, &active_keeps);
    apply_runtime_state(&mut fan_out, keeping_child, active_keep);

    let group_key = fan_out.group_key();
    let group_keeping = fan_out.has_keeping();
    let group_has_winner = active_keep.is_some();
    let confirming = workspace
        .code_state
        .compare
        .confirm_commit
        .get(&fan_out.group)
        .map(String::as_str);
    let undoing = workspace.code_state.compare.undoing.contains(&fan_out.group)
        || active_keep.is_some_and(|kept| workspace.code_state.compare.undoing.contains(&kept.child));
    let discarding = workspace.code_state.compare.discarding.contains(&fan_out.group);
    let stoppable = fan_out.stoppable();
    let show_discard = !parent_dormant && !group_has_winner && fan_out.can_discard_all(can_compare, discarding);
    let show_refresh = keep_supported
        && fan_out.attempts.iter().any(|attempt| {
            attempt.branch.is_some() || workspace.code_state.compare.previews.get(&attempt.id).is_some()
        });
    let now = crate::code::now_ms();
    let group_for_discard = fan_out.group.clone();
    let header = h_flex()
        .w_full()
        .gap(px(6.))
        .pb(px(4.))
        .px(px(8.))
        .items_center()
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_size(px(13.))
                .text_color(palette.foreground)
                .child(fan_out.header()),
        )
        .when(show_refresh, |line| {
            line.child(
                nexus_desktop_ui::buttons::small_icon_button(
                    ("compare-refresh", group_key),
                    Lucide::RefreshCw,
                    palette,
                )
                .tip_icon("Refresh merge status")
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.force_refresh_compare_previews(cx);
                })),
            )
        })
        .when(!stoppable.is_empty(), |line| {
            line.child(
                ui::ghost_button(("compare-stop-all", group_key), "Stop all", palette).on_click(cx.listener(
                    move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.stop_subsessions(stoppable.clone(), cx);
                    },
                )),
            )
        })
        .when(show_discard, |line| {
            let parent = parent_id.clone();
            let group = group_for_discard.clone();
            line.child(
                ui::ghost_button(("compare-discard-all", group_key), "Discard all", palette).on_click(cx.listener(
                    move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.discard_compare_group(parent.clone(), group.clone(), cx);
                    },
                )),
            )
        });
    let ctx = RowCtx {
        group: &fan_out.group,
        group_key,
        keep_supported,
        group_keeping,
        group_has_winner,
        confirming,
        selected_diff: workspace.selected_compare_diff_child(),
        active_keep,
        undoing,
        palette,
    };
    let rows = fan_out.attempts.iter().enumerate().map(|(ix, attempt)| {
        let preview = workspace.code_state.compare.previews.get(&attempt.id);
        let status = attempt.live_status(now, || workspace.runs(&attempt.id)?.retry(&attempt.id));
        attempt_row(ix, attempt, preview, status, &ctx, cx)
    });
    v_flex()
        .id(("compare-card", group_key))
        .w_full()
        .gap(px(2.))
        .p(px(8.))
        .rounded(px(radius::CARD))
        .border_1()
        .border_color(palette.border)
        .bg(palette.raised)
        .child(header)
        .children(rows)
        .into_any_element()
}

struct RowCtx<'a> {
    group: &'a str,
    group_key: u64,
    keep_supported: bool,
    group_keeping: bool,
    group_has_winner: bool,
    confirming: Option<&'a str>,
    selected_diff: Option<&'a str>,
    active_keep: Option<&'a CompareKept>,
    undoing: bool,
    palette: Palette,
}

fn attempt_row(
    ix: usize,
    attempt: &Attempt,
    preview: Option<&PreviewLoad>,
    status: String,
    ctx: &RowCtx<'_>,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let palette = ctx.palette;
    let key = ctx.group_key.wrapping_mul(31).wrapping_add(ix as u64);
    let element_id = |name: &'static str| ElementId::NamedInteger(name.into(), key);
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
        .children(attempt.effort.map(|level| {
            div()
                .flex_none()
                .text_color(palette.text_2())
                .child(nexus_desktop_new_session::chips::effort_name(level))
        }))
        .child(div().flex_1())
        .child(
            div()
                .min_w_0()
                .text_color(if attempt.state == AttemptState::Kept {
                    palette.foreground
                } else {
                    palette.text_3()
                })
                .when(attempt.state == AttemptState::Kept, |el| {
                    el.font_weight(FontWeight::MEDIUM)
                })
                .child(status),
        );

    let badge = (attempt.state == AttemptState::Done && ctx.keep_supported && attempt.branch.is_some())
        .then(|| preview_badge(preview))
        .flatten();
    let stat_line = attempt.stat_line();
    let metrics = (stat_line.is_some() || badge.is_some()).then(|| {
        h_flex()
            .w_full()
            .pl(px(24.))
            .gap(px(8.))
            .flex_wrap()
            .children(stat_line.map(|stat| {
                div()
                    .truncate()
                    .text_size(px(11.5))
                    .text_color(palette.text_3())
                    .font_family("monospace")
                    .child(stat)
            }))
            .children(badge.map(|badge| {
                let color = match badge.tone {
                    BadgeTone::Muted => palette.text_3(),
                    BadgeTone::Warning => palette.status_waiting,
                    BadgeTone::Danger => palette.destructive,
                };
                div()
                    .id(element_id("compare-badge"))
                    .text_size(px(11.5))
                    .text_color(color)
                    .child(badge.text)
            }))
    });

    let is_previewed = ctx.selected_diff == Some(attempt.id.as_str());
    let is_confirming = ctx.confirming == Some(attempt.id.as_str()) && !ctx.group_keeping;
    let confirm_files = is_confirming.then(|| uncommitted_files(preview)).flatten();

    let mut actions: Vec<AnyElement> = Vec::new();
    for action in attempt.actions() {
        let id = attempt.id.clone();
        match action {
            AttemptAction::Keep => {
                if ctx.group_has_winner {
                    continue;
                }
                let blocked = keep_block_reason(ctx.keep_supported, ctx.group_keeping, preview);
                let label = if attempt.state == AttemptState::Keeping {
                    "Keeping…"
                } else {
                    "Keep this one"
                };
                let group = ctx.group.to_string();
                let btn = ui::button(element_id("compare-keep"), label, palette)
                    .when(blocked.is_none(), |btn| {
                        btn.on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.keep_compare_attempt(group.clone(), id.clone(), false, cx);
                        }))
                    })
                    .when_some(blocked, |btn, why| btn.opacity(0.45).cursor_default().tip_disabled(why));
                actions.push(btn.into_any_element());
            }
            AttemptAction::Diff => {
                let btn = if is_previewed {
                    ui::button(element_id("compare-diff"), "Diff", palette)
                } else {
                    ui::ghost_button(element_id("compare-diff"), "Diff", palette)
                }
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.review_subsession_diff(id.clone(), window, cx);
                }));
                actions.push(btn.into_any_element());
            }
            AttemptAction::Open => {
                let btn = ui::ghost_button(element_id("compare-open"), "Open \u{2197}", palette).on_click(cx.listener(
                    move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.open_subsession_beside(&id, window, cx);
                    },
                ));
                actions.push(btn.into_any_element());
            }
        }
    }

    if attempt.state == AttemptState::Kept
        && let Some(kept) = ctx.active_keep.filter(|k| k.child == attempt.id)
    {
        match undo_state(kept, preview, ctx.undoing) {
            UndoState::Hidden => {}
            UndoState::Available(undo) => {
                let title = attempt.title.clone();
                actions.insert(
                    0,
                    ui::button(element_id("compare-undo"), "Undo", palette)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.undo_compare_keep(undo.clone(), title.clone(), cx);
                        }))
                        .into_any_element(),
                );
            }
            UndoState::Blocked { reason } => {
                actions.insert(
                    0,
                    ui::button(element_id("compare-undo"), "Undo", palette)
                        .opacity(0.45)
                        .cursor_default()
                        .tip_disabled(reason)
                        .into_any_element(),
                );
            }
        }
    }

    let confirm_row = confirm_files.map(|files| {
        let group_ok = ctx.group.to_string();
        let group_cancel = ctx.group.to_string();
        let id_ok = attempt.id.clone();
        h_flex()
            .pl(px(24.))
            .pt(px(4.))
            .gap(px(6.))
            .items_center()
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(palette.foreground)
                    .child(commit_prompt_text(files)),
            )
            .child(
                ui::primary_button(element_id("compare-commit-keep"), "Commit & keep", palette).on_click(cx.listener(
                    move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.keep_compare_attempt(group_ok.clone(), id_ok.clone(), true, cx);
                    },
                )),
            )
            .child(
                ui::ghost_button(element_id("compare-commit-cancel"), "Cancel", palette).on_click(cx.listener(
                    move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.cancel_commit_confirm(&group_cancel, cx);
                    },
                )),
            )
    });

    v_flex()
        .id(element_id("compare-attempt"))
        .w_full()
        .gap(px(2.))
        .px(px(8.))
        .py(px(6.))
        .rounded(px(radius::CONTROL))
        .border_1()
        .border_color(if is_previewed {
            palette.border
        } else {
            transparent_black()
        })
        .when(is_previewed || attempt.state == AttemptState::Kept, |row| {
            row.bg(palette.selected)
        })
        .hover(|style| style.bg(palette.hover))
        .child(head)
        .children(attempt.summary.clone().map(|summary| {
            div()
                .w_full()
                .pl(px(24.))
                .truncate()
                .text_size(px(12.5))
                .text_color(palette.text_2())
                .child(summary)
        }))
        .children(metrics)
        .children(confirm_row)
        .when(!actions.is_empty(), |row| {
            row.child(h_flex().pl(px(24.)).pt(px(2.)).gap(px(6.)).children(actions))
        })
        .into_any_element()
}

impl FanOut {
    fn group_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.group.hash(&mut hasher);
        hasher.finish()
    }
}
