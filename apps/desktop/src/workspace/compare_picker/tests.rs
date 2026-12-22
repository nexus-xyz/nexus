use std::sync::Arc;

use gpui_kit::{Entity, Keystroke, TestAppContext, VisualTestContext};
use nexus_workbench::event::{SessionAgent, ThreadStatus, Via};
use nexus_workbench::linked::merge::{MergePreview, MergePreviewStatus};

use super::*;
use crate::workspace::machine_source::MachineSource;
use crate::workspace::overlay::{Overlay, OverlaySlot};
use crate::workspace::{Auth, View, Workspace};
use core::prelude::v1::test;

mod catalog;
mod selection;

fn row(agent: SessionAgent, model: Option<&str>, disabled: Option<&str>) -> ComparePickerRow {
    ComparePickerRow {
        agent,
        model: model.map(String::from),
        agent_label: nexus_workbench::driver::label(agent).to_string(),
        model_label: model.unwrap_or("Default").into(),
        payer: payer_label(agent, Via::Subscription, "Acme"),
        disabled_reason: disabled.map(String::from),
        count: 0,
        levels: Vec::new(),
        efforts: Default::default(),
    }
}

fn preview(status: MergePreviewStatus, parent_head: &str) -> MergePreview {
    MergePreview {
        parent_branch: Some("main".into()),
        child_snapshot: Some("reviewed".into()),
        parent_head: Some(parent_head.into()),
        child_head: Some("c1".into()),
        child_uncommitted: 0,
        parent_uncommitted: 0,
        status,
        summary: None,
        tests: None,
        result_status: None,
    }
}

fn key(child_updated_at: i64, generation: u64) -> PreviewKey {
    PreviewKey {
        parent_updated_at: 10,
        parent_last_seq: 5,
        parent_dormant: false,
        child_updated_at,
        child_status: ThreadStatus::Idle,
        child_dormant: false,
        active_keep_count: 0,
        generation,
    }
}

#[test]
fn picker_enforces_two_to_four_cap_duplicates_and_disabled_rows() {
    let mut state = ComparePickerState::new(
        "t_lead".into(),
        "Compare two solutions".into(),
        true,
        vec![
            row(SessionAgent::Claude, Some("claude-sonnet-4-6"), None),
            row(SessionAgent::Codex, None, None),
            row(SessionAgent::Antigravity, None, Some("Not installed")),
        ],
        true,
    );
    assert!(!state.can_submit());
    assert_eq!(state.footer_label(), "Pick 2 to 4 models");

    // Disabled row cannot be selected.
    state.increment(2);
    assert_eq!(state.total(), 0);

    // Duplicate selection Claude x 2 enables submission.
    state.increment(0);
    assert!(!state.can_submit());
    assert_eq!(state.footer_label(), "Pick 1 more to compare");
    state.increment(0);
    assert!(state.can_submit());
    assert_eq!(state.footer_label(), "Starts 2 isolated worktrees");
    assert_eq!(state.submit_label(), "Compare 2");

    // Cap at 4 total across rows.
    state.increment(1);
    state.increment(1);
    assert_eq!(state.total(), 4);
    assert!(!state.can_increment(0));
    state.increment(0);
    assert_eq!(state.total(), 4);

    let specs = state.specs();
    assert_eq!(specs.len(), 4);
    assert_eq!(specs[0].agent, SessionAgent::Claude);
    assert_eq!(specs[1].agent, SessionAgent::Claude);
    assert_eq!(specs[2].agent, SessionAgent::Codex);
    assert_eq!(specs[3].agent, SessionAgent::Codex);

    state.decrement(0);
    assert_eq!(state.total(), 3);
    assert!(state.can_increment(1));
}

#[test]
fn payer_label_inherits_plan_or_budget_and_forces_subscription_without_gateway() {
    assert_eq!(
        payer_label(SessionAgent::Claude, Via::Subscription, "Acme"),
        "Claude plan"
    );
    assert_eq!(payer_label(SessionAgent::Claude, Via::Nexus, "Acme"), "Acme budget");
    assert_eq!(payer_label(SessionAgent::Claude, Via::Nexus, ""), "Team budget");
    // Antigravity has no Gateway route, so it stays on its own plan even when the parent uses Nexus.
    assert!(
        payer_label(SessionAgent::Antigravity, Via::Nexus, "Acme").contains("plan"),
        "{}",
        payer_label(SessionAgent::Antigravity, Via::Nexus, "Acme")
    );
    // Nexus's own agent runs through Gateway (budget).
    assert_eq!(
        payer_label(SessionAgent::Nexus, Via::Subscription, "Acme"),
        "Acme budget"
    );
}

#[test]
fn preview_cache_deduplicates_same_key_and_drops_stale_replies() {
    let mut cache = PreviewCache::default();
    let k1 = key(100, cache.generation());
    assert!(cache.begin("t_a", k1.clone()));
    assert!(!cache.begin("t_a", k1.clone()));
    assert_eq!(cache.get("t_a"), Some(&PreviewLoad::Loading));

    let k2 = key(200, cache.generation());
    assert!(cache.begin("t_a", k2.clone()));

    // Late reply for k1 must be dropped.
    assert!(!cache.finish("t_a", &k1, Ok(preview(MergePreviewStatus::Clean, "h1"))));
    assert_eq!(cache.get("t_a"), Some(&PreviewLoad::Loading));

    // Reply for k2 lands.
    assert!(cache.finish("t_a", &k2, Ok(preview(MergePreviewStatus::UpToDate, "h2"))));
    assert_eq!(
        cache.get("t_a"),
        Some(&PreviewLoad::Ready(preview(MergePreviewStatus::UpToDate, "h2")))
    );

    // Settling the parent changes the key so a fresh preview is fetched immediately.
    let mut settled_parent = key(200, cache.generation());
    settled_parent.parent_dormant = true;
    assert!(cache.begin("t_a", settled_parent));

    // Invalidation bumps generation so the previous key is rejected.
    cache.invalidate_all();
    assert!(!cache.finish("t_a", &k2, Ok(preview(MergePreviewStatus::Clean, "h1"))));
    let k3 = key(200, cache.generation());
    assert!(cache.begin("t_a", k3));
}

#[test]
fn feature_gates_allow_local_and_reject_unknown_remote_machine() {
    assert!(compare_supported(None));
    assert!(checked_keep_supported(None));
    assert!(!compare_supported(Some("old-remote-without-feature")));
    assert!(!checked_keep_supported(Some("old-remote-without-feature")));
}

fn fixture(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let (gateway, _gateway_events) = crate::gateway::Gateway::start();
    let (_send, events) = futures::channel::mpsc::unbounded();
    let (_arrive, arrivals) = futures::channel::mpsc::unbounded();
    let (workspace, cx) = cx.add_window_view(|window, cx| {
        let mut workspace = Workspace::with_machine_source(
            Arc::new(gateway),
            events,
            arrivals,
            false,
            MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = gpui_kit::Task::ready(());
        workspace
    });
    workspace.update_in(cx, |workspace, _, _| {
        workspace.auth = Auth::SignedIn;
        workspace.view = View::Chat;
    });
    (workspace, cx)
}

#[gpui_kit::test]
fn picker_opens_closes_on_escape_and_drops_stale_preview_reply(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_overlay(Overlay::ComparePicker(ComparePickerState::sample()));
        assert!(workspace.overlay.compare_picker().is_some());
        workspace.on_keystroke(&Keystroke::parse("escape").unwrap(), window, cx);
        assert!(workspace.overlay.compare_picker().is_none());

        let old_key = key(1, workspace.code_state.compare.previews.generation());
        assert!(workspace.code_state.compare.previews.begin("t_child", old_key.clone()));
        let new_key = key(2, workspace.code_state.compare.previews.generation());
        assert!(workspace.code_state.compare.previews.begin("t_child", new_key.clone()));
        assert!(!workspace.code_state.compare.previews.finish(
            "t_child",
            &old_key,
            Ok(preview(MergePreviewStatus::Clean, "old"))
        ));
        assert!(workspace.code_state.compare.previews.finish(
            "t_child",
            &new_key,
            Ok(preview(
                MergePreviewStatus::Conflict {
                    paths: vec!["a.rs".into()]
                },
                "new"
            ))
        ));
        assert!(matches!(
            workspace.code_state.compare.previews.get("t_child"),
            Some(PreviewLoad::Ready(p)) if matches!(p.status, MergePreviewStatus::Conflict { .. })
        ));
    });
}

fn agent_info(agent: SessionAgent, installed: bool, models: &[&str]) -> nexus_workbench::api::AgentInfo {
    nexus_workbench::api::AgentInfo {
        agent,
        path: installed.then(|| format!("/fixture/{}", agent.as_str())),
        version: None,
        problem: None,
        models: Some(
            models
                .iter()
                .map(|id| nexus_workbench::agent_models::Model {
                    id: (*id).into(),
                    name: (*id).into(),
                    synthetic_default: false,
                    resolved_id: None,
                    fast: false,
                    efforts: Vec::new(),
                })
                .collect(),
        ),
    }
}

fn code_session(id: &str, agent: &str) -> crate::code::CodeSession {
    let thread = serde_json::from_value(serde_json::json!({
        "id": id,
        "projectId": "local-project",
        "title": "Fixture",
        "agent": agent,
        "model": null,
        "permissionMode": "default",
        "via": "nexus",
        "status": "idle",
        "costUsd": 0.0,
        "nexusSessions": [],
        "contextTokens": null,
        "contextWindow": null,
        "createdAt": 0,
        "updatedAt": 1,
        "archived": false,
    }))
    .expect("fixture thread");
    crate::code::CodeSession::of(thread)
}

#[gpui_kit::test]
fn compare_picker_lists_all_builtin_agents_without_switch_filtering_or_auto_row(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, cx) = fixture(cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.projects = vec![crate::code::CodeProject {
            id: "local-project".into(),
            name: "Local".into(),
            branch: Some("main".into()),
            pinned: false,
            remotes: Vec::new(),
            sessions: vec![
                code_session("t_claude", "claude"),
                code_session("t_opencode", "opencode"),
                code_session("t_antigravity", "antigravity"),
            ],
            machine: None,
            added_at: 0,
            empty_workspace: false,
        }];
        workspace.view = View::Code(crate::workspace::code_view::new_code_view(
            "t_claude".into(),
            window,
            cx,
        ));

        // Before local agents arrive, picker stays in loading state and populates once agents land.
        workspace.code_agents.clear();
        workspace.open_compare_picker("t_claude".into(), "Compare approaches".into(), true, cx);
        assert!(workspace.overlay.compare_picker().is_some_and(|s| !s.ready));

        workspace.code_agents = vec![
            agent_info(SessionAgent::Claude, true, &["claude-sonnet-4-6"]),
            agent_info(SessionAgent::Codex, true, &["gpt-5"]),
            agent_info(SessionAgent::Antigravity, true, &["gemini-2.5-pro"]),
            agent_info(SessionAgent::Opencode, true, &["zai/glm-5"]),
            agent_info(SessionAgent::Grok, false, &[]),
            agent_info(SessionAgent::Nexus, false, &[]),
        ];
        workspace.refresh_compare_picker_rows(cx);

        let state = workspace.overlay.compare_picker().expect("picker open");
        assert!(state.ready, "picker must be ready without opening composer model menu");
        assert!(
            state
                .rows
                .iter()
                .all(|row| row.model.as_deref() != Some(crate::workspace::code_picker::AUTO)),
            "compare picker must never emit synthetic auto model row"
        );
        // Inside a Claude session, non-switchable agents like Antigravity (and OpenCode when offered) appear.
        assert!(
            state
                .rows
                .iter()
                .any(|row| row.agent == SessionAgent::Claude && row.disabled_reason.is_none())
        );
        assert!(
            state
                .rows
                .iter()
                .any(|row| row.agent == SessionAgent::Codex && row.disabled_reason.is_none())
        );
        if crate::workspace::harness::offers_agent_on(SessionAgent::Antigravity, false) {
            assert!(
                state
                    .rows
                    .iter()
                    .any(|row| row.agent == SessionAgent::Antigravity && row.disabled_reason.is_none()),
                "Antigravity must appear inside a Claude session"
            );
        }
        if crate::workspace::harness::offers_agent_on(SessionAgent::Opencode, false) {
            assert!(
                state
                    .rows
                    .iter()
                    .any(|row| row.agent == SessionAgent::Opencode && row.disabled_reason.is_none()),
                "OpenCode must appear inside a Claude session"
            );
        }
        if crate::workspace::harness::offers_agent_on(SessionAgent::Grok, false) {
            assert!(
                state
                    .rows
                    .iter()
                    .any(|row| row.agent == SessionAgent::Grok
                        && row.disabled_reason.as_deref() == Some("Not installed")),
                "Uninstalled Grok must appear as Not installed"
            );
        }
        assert!(
            state
                .rows
                .iter()
                .any(|row| row.agent == SessionAgent::Nexus && row.disabled_reason.as_deref() == Some("Not installed"))
        );

        // Inside non-switchable parents (OpenCode and Antigravity), Claude and Codex must still appear.
        for parent in ["t_opencode", "t_antigravity"] {
            workspace.view = View::Code(crate::workspace::code_view::new_code_view(parent.into(), window, cx));
            let (rows, ready) = workspace.compare_picker_rows(Via::Subscription, cx);
            assert!(ready, "{parent} compare picker must be ready");
            assert!(
                rows.iter()
                    .any(|row| row.agent == SessionAgent::Claude && row.disabled_reason.is_none()),
                "Claude must appear inside {parent}"
            );
            assert!(
                rows.iter()
                    .any(|row| row.agent == SessionAgent::Codex && row.disabled_reason.is_none()),
                "Codex must appear inside {parent}"
            );
        }
    });
}

fn compare_child_session(id: &str, parent: &str, group: &str, agent: &str, worktree: bool) -> crate::code::CodeSession {
    let mut value = serde_json::json!({
        "id": id,
        "projectId": "local-project",
        "title": id,
        "agent": agent,
        "model": null,
        "permissionMode": "default",
        "via": "nexus",
        "status": "idle",
        "costUsd": 0.0,
        "nexusSessions": [],
        "contextTokens": null,
        "contextWindow": null,
        "createdAt": 1,
        "updatedAt": 2,
        "archived": false,
        "parentThreadId": parent,
        "groupId": group,
    });
    if worktree {
        value["worktree"] = serde_json::json!({
            "path": format!("/tmp/wt-{id}"),
            "branch": format!("nexus/{id}"),
            "base": "abc",
            "removed": false,
        });
    }
    let thread = serde_json::from_value(value).expect("child thread");
    crate::code::CodeSession::of(thread)
}

#[gpui_kit::test]
fn compare_card_remeasures_when_preview_or_confirm_commit_changes_row_shape(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    workspace.update_in(cx, |workspace, window, cx| {
        let child_a = compare_child_session("t_a", "t_lead", "cmp_1", "claude", true);
        let child_b = compare_child_session("t_b", "t_lead", "cmp_1", "codex", false);
        workspace.projects = vec![crate::code::CodeProject {
            id: "local-project".into(),
            name: "Local".into(),
            branch: Some("main".into()),
            pinned: false,
            remotes: Vec::new(),
            sessions: vec![code_session("t_lead", "claude"), child_a, child_b],
            machine: None,
            added_at: 0,
            empty_workspace: false,
        }];
        let mut view = crate::workspace::code_view::new_code_view("t_lead".into(), window, cx);
        let compare_block =
            nexus_desktop_models::code_blocks::Block::Compare(Box::new(nexus_workbench::event::CompareStarted {
                group: "cmp_1".into(),
                prompt: "Compare two fixes".into(),
                base: "abc".into(),
                attempts: vec!["t_a".into(), "t_b".into()],
            }));
        view.blocks.push(compare_block);
        view.list.reset(view.blocks.len());
        workspace.view = View::Code(view);

        // The transcript can arrive first. A quiet child only changes in the next overview.
        let mut running = workspace.projects[0].sessions[1]
            .linked
            .as_deref()
            .expect("attempt")
            .clone();
        running.status = ThreadStatus::Running;
        let done = std::mem::replace(
            &mut workspace.projects[0].sessions[1],
            crate::code::CodeSession::of(running),
        );
        crate::workspace::compare_card::update_cards(workspace, cx);
        assert!(workspace.code_state.compare.previews.get("t_a").is_none());
        workspace.projects[0].sessions[1] = done;
        crate::workspace::compare_card::update_cards(workspace, cx);
        assert!(workspace.code_state.compare.previews.get("t_a").is_some());
        workspace.code_state.compare.previews.invalidate_all();
        workspace.code_state.compare.drawn.clear();
        // No compare measurement on unchanged frames.
        crate::workspace::subsession_card::poll(workspace, cx);
        assert!(workspace.code_state.compare.drawn.is_empty());
        // First pass measures row 0; immediate repeat with unchanged shape does nothing.
        assert_eq!(crate::workspace::compare_card::remeasure_changed(workspace), vec![0]);
        assert!(crate::workspace::compare_card::remeasure_changed(workspace).is_empty());

        // Landing a preview with summary + ChildUncommitted changes the card's height and triggers remeasure.
        let k = key(10, workspace.code_state.compare.previews.generation());
        assert!(workspace.code_state.compare.previews.begin("t_a", k.clone()));
        assert!(workspace.code_state.compare.previews.finish(
            "t_a",
            &k,
            Ok(MergePreview {
                parent_branch: Some("main".into()),
                child_snapshot: Some("reviewed".into()),
                parent_head: Some("h0".into()),
                child_head: Some("c1".into()),
                child_uncommitted: 2,
                parent_uncommitted: 0,
                status: MergePreviewStatus::ChildUncommitted { files: 2 },
                summary: Some("Refactored lock order.".into()),
                tests: Some("Tests: 8 passed".into()),
                result_status: Some(nexus_workbench::linked::results::ResultStatus::Completed),
            }),
        ));
        assert_eq!(crate::workspace::compare_card::remeasure_changed(workspace), vec![0]);
        let fp_before_confirm = workspace.code_state.compare.drawn.get(&0).copied();

        // Clicking Keep on ChildUncommitted opens the inline confirm row and updates the measured fingerprint.
        workspace.keep_compare_attempt("cmp_1".into(), "t_a".into(), false, cx);
        let fp_confirm = workspace.code_state.compare.drawn.get(&0).copied();
        assert_ne!(fp_before_confirm, fp_confirm);
        assert!(crate::workspace::compare_card::remeasure_changed(workspace).is_empty());

        // Cancelling the inline confirm prompt restores the pre-confirm fingerprint.
        workspace.cancel_commit_confirm("cmp_1", cx);
        assert_eq!(workspace.code_state.compare.drawn.get(&0).copied(), fp_before_confirm);

        workspace.keep_compare_attempt("cmp_1".into(), "t_a".into(), false, cx);
        workspace.activated(cx);
        assert_eq!(
            workspace
                .code_state
                .compare
                .confirm_commit
                .get("cmp_1")
                .map(String::as_str),
            Some("t_a")
        );
        workspace.force_refresh_compare_previews(cx);
        assert!(workspace.code_state.compare.confirm_commit.is_empty());
        // The remaining Open button must not mask the addition of Undo at narrow widths.
        if let View::Code(view) = &mut workspace.view {
            use nexus_desktop_models::code_blocks::{Block, CompareResolution};
            view.blocks.push(Block::CompareResolution {
                text: "kept".into(),
                event: Box::new(CompareResolution::Kept(nexus_workbench::event::CompareKept {
                    child: "t_a".into(),
                    group: Some("cmp_1".into()),
                    branch: "attempt".into(),
                    into: "main".into(),
                    before_head: "h0".into(),
                    merge_commit: Some("m1".into()),
                    discarded: vec![],
                })),
            });
            view.list.reset(view.blocks.len());
        }
        crate::workspace::compare_card::update_cards(workspace, cx);
        let k = key(15, workspace.code_state.compare.previews.generation());
        workspace.code_state.compare.previews.begin("t_a", k.clone());
        assert!(workspace.code_state.compare.previews.finish(
            "t_a",
            &k,
            Ok(preview(MergePreviewStatus::AlreadyKept { winner: "t_a".into() }, "m1"))
        ));
        assert_eq!(crate::workspace::compare_card::remeasure_changed(workspace), vec![0]);
        assert!(crate::workspace::compare_card::remeasure_changed(workspace).is_empty());

        // Leaving View::Code clears stale per-session fingerprints.
        workspace.view = View::Chat;
        assert!(crate::workspace::compare_card::remeasure_changed(workspace).is_empty());
        assert!(workspace.code_state.compare.drawn.is_empty());
        assert!(workspace.code_state.compare.drawn_thread.is_none());
    });
}

#[gpui_kit::test]
fn focus_preserves_merge_previews_and_explicit_refresh_invalidates_them(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    let committed_events = std::rc::Rc::new(std::cell::Cell::new(0usize));
    let seen = committed_events.clone();
    let changes = workspace.update_in(cx, |workspace, window, cx| {
        let child_a = compare_child_session("t_a", "t_lead", "cmp_1", "claude", true);
        let child_b = compare_child_session("t_b", "t_lead", "cmp_1", "codex", true);
        workspace.projects = vec![crate::code::CodeProject {
            id: "local-project".into(),
            name: "Local".into(),
            branch: Some("main".into()),
            pinned: false,
            remotes: Vec::new(),
            sessions: vec![code_session("t_lead", "claude"), child_a, child_b],
            machine: None,
            added_at: 0,
            empty_workspace: false,
        }];
        let view = crate::workspace::code_view::new_code_view("t_lead".into(), window, cx);
        workspace.view = View::Code(view);

        // No compare cards yet: refresh_side and activated must not churn preview generations.
        let gen0 = workspace.code_state.compare.previews.generation();
        workspace.refresh_side(cx);
        workspace.activated(cx);
        assert_eq!(workspace.code_state.compare.previews.generation(), gen0);

        // A side refresh reads Git again. Window activation keeps the same preview and summary.
        if let View::Code(view) = &mut workspace.view {
            view.blocks
                .push(nexus_desktop_models::code_blocks::Block::Compare(Box::new(
                    nexus_workbench::event::CompareStarted {
                        group: "cmp_1".into(),
                        prompt: "Compare two fixes".into(),
                        base: "abc".into(),
                        attempts: vec!["t_a".into(), "t_b".into()],
                    },
                )));
        }
        workspace.refresh_side(cx);
        let gen1 = workspace.code_state.compare.previews.generation();
        assert!(gen1 > gen0);
        let cache = &mut workspace.code_state.compare.previews;
        let reviewed = cache.entries["t_a"].key.clone();
        let pending = cache.entries["t_b"].key.clone();
        let mut merged = preview(MergePreviewStatus::UpToDate, "h0");
        merged.summary = Some("No changes needed.".into());
        assert!(cache.finish("t_a", &reviewed, Ok(merged.clone())));
        for _ in 0..2 {
            workspace.activated(cx);
            crate::workspace::compare_card::update_cards(workspace, cx);
            let cache = &workspace.code_state.compare.previews;
            assert_eq!(cache.generation(), gen1);
            assert!(matches!(cache.get("t_a"), Some(PreviewLoad::Ready(value)) if value == &merged));
        }
        // Returning during another attempt's outstanding check must still admit its reply.
        assert!(workspace.code_state.compare.previews.finish(
            "t_b",
            &pending,
            Ok(preview(MergePreviewStatus::Clean, "h0"))
        ));
        workspace.force_refresh_compare_previews(cx);
        assert!(workspace.code_state.compare.previews.generation() > gen1);
        assert!(
            !workspace
                .code_state
                .compare
                .previews
                .finish("t_a", &reviewed, Ok(merged))
        );

        // Changes::committed emits ChangesEvent::Committed on Ok(GitState) and not on Err.
        let changes = cx.new(|cx| {
            crate::side::changes::Changes::new(
                Some("t_lead".into()),
                crate::side::Place::Here(Err("fixture".into())),
                false,
                window,
                cx,
            )
        });
        cx.subscribe(&changes, move |_, _, event, _| {
            if matches!(event, crate::side::changes::ChangesEvent::Committed) {
                seen.set(seen.get() + 1);
            }
        })
        .detach();
        let (tx_err, rx_err) = futures::channel::oneshot::channel();
        let _ = tx_err.send(Err("commit failed".into()));
        changes.update(cx, |changes, cx| changes.committed(rx_err, window, cx));
        changes
    });
    cx.run_until_parked();
    assert_eq!(committed_events.get(), 0, "failed commit must not emit Committed");

    workspace.update_in(cx, |_, window, cx| {
        let (tx_ok, rx_ok) = futures::channel::oneshot::channel();
        let _ = tx_ok.send(Ok(nexus_workbench::GitState {
            path: "/tmp/repo".into(),
            branch: Some("main".into()),
            branches: vec!["main".into()],
            uncommitted: None,
            repos: None,
            upstream: None,
            base: None,
        }));
        changes.update(cx, |changes, cx| changes.committed(rx_ok, window, cx));
    });
    cx.run_until_parked();
    assert_eq!(committed_events.get(), 1, "successful commit must emit Committed once");
}

fn attempt_session(id: &str, parent: &str, agent: &str, path: &str) -> crate::code::CodeSession {
    let thread: nexus_workbench::event::ThreadSummary = serde_json::from_value(serde_json::json!({
        "id": id,
        "projectId": "proj",
        "title": id,
        "agent": agent,
        "model": null,
        "permissionMode": "default",
        "via": "nexus",
        "status": "idle",
        "costUsd": 0.0,
        "nexusSessions": [],
        "contextTokens": null,
        "contextWindow": null,
        "createdAt": 1,
        "updatedAt": 2,
        "archived": false,
        "parentThreadId": parent,
        "worktree": {
            "path": path,
            "branch": format!("nexus/{id}"),
            "base": "deadbeef",
            "removed": false,
        },
    }))
    .expect("thread");
    crate::code::CodeSession::of(thread)
}

#[gpui_kit::test]
fn review_diff_stays_on_parent_swaps_attempts_drops_stale_and_clears(cx: &mut TestAppContext) {
    let (workspace, cx) = crate::workspace::code_nav::tests::fixture(cx);
    let dir_a = std::env::temp_dir().join(format!("nexus-cmp-diff-a-{}", uuid::Uuid::new_v4().simple()));
    let dir_b = std::env::temp_dir().join(format!("nexus-cmp-diff-b-{}", uuid::Uuid::new_v4().simple()));
    workspace.update(cx, |workspace, _| {
        workspace.projects[0].sessions.push(attempt_session(
            "child-a",
            "nav-test",
            "claude",
            &dir_a.to_string_lossy(),
        ));
        workspace.projects[0].sessions.push(attempt_session(
            "child-b",
            "nav-test",
            "codex",
            &dir_b.to_string_lossy(),
        ));
        let mut other = crate::workspace::session_keys::tests::session("other-parent");
        other.project_id = "proj".into();
        workspace.projects[0].sessions.push(other);
        if let View::Code(view) = &mut workspace.view {
            view.blocks
                .push(nexus_desktop_models::code_blocks::Block::Compare(Box::new(
                    nexus_workbench::event::CompareStarted {
                        group: "cmp_diff".into(),
                        prompt: "Diff test".into(),
                        base: "deadbeef".into(),
                        attempts: vec!["child-a".into(), "child-b".into()],
                    },
                )));
        }
    });

    let (weak_a, id_a) = workspace.update_in(cx, |workspace, window, cx| {
        workspace.review_subsession_diff("child-a".into(), window, cx);
        assert!(matches!(&workspace.view, View::Code(view) if view.id == "nav-test"));
        assert!(workspace.side.showing(crate::workspace::side_pane::Tool::Changes));
        assert_eq!(workspace.selected_compare_diff_child(), Some("child-a"));
        assert!(
            workspace.side.session_changes().is_none(),
            "parent Changes should stay lazy"
        );
        let selected = workspace.code_state.compare.selected_diff.as_ref().expect("selected");
        let id_a = selected.changes.entity_id();
        let weak_a = selected.changes.downgrade();

        // Clicking the same attempt again reuses the existing Changes entity.
        workspace.review_subsession_diff("child-a".into(), window, cx);
        let again = workspace.code_state.compare.selected_diff.as_ref().expect("selected");
        assert_eq!(again.changes.entity_id(), id_a);

        // Switching to child-b keeps the parent open and replaces child-a's Changes entity.
        workspace.review_subsession_diff("child-b".into(), window, cx);
        assert!(matches!(&workspace.view, View::Code(view) if view.id == "nav-test"));
        assert_eq!(workspace.selected_compare_diff_child(), Some("child-b"));
        let selected_b = workspace.code_state.compare.selected_diff.as_ref().expect("selected");
        assert_ne!(selected_b.changes.entity_id(), id_a);

        // Diff comments from child-b attach to child-b, never to the parent.
        let comment = nexus_workbench::diff_comment::DiffComment {
            id: "c1".into(),
            path: "src/lib.rs".into(),
            range: "lines 1-2".into(),
            quote: "fn x() {}".into(),
            text: "looks clean".into(),
        };
        let changes_b = selected_b.changes.clone();
        workspace.on_changes_event(
            &changes_b,
            &crate::side::changes::ChangesEvent::Comment(comment),
            window,
            cx,
        );
        assert!(!workspace.code_state.diff_comments.contains_key("nav-test"));
        assert_eq!(workspace.code_state.diff_comments.get("child-b").map(Vec::len), Some(1));

        // A completed commit from the selected attempt's Changes view invalidates compare previews.
        let gen_before = workspace.code_state.compare.previews.generation();
        workspace.on_changes_event(&changes_b, &crate::side::changes::ChangesEvent::Committed, window, cx);
        assert!(workspace.code_state.compare.previews.generation() > gen_before);
        (weak_a, id_a)
    });

    cx.run_until_parked();
    assert_ne!(
        id_a,
        workspace.read_with(cx, |w, _| {
            w.code_state
                .compare
                .selected_diff
                .as_ref()
                .expect("b")
                .changes
                .entity_id()
        })
    );
    assert!(
        weak_a.upgrade().is_none(),
        "dropped child-a Changes entity cannot accept late diff loads"
    );

    workspace.update_in(cx, |workspace, window, cx| {
        // A comment from an unrelated stale Changes entity is ignored.
        let stale = cx.new(|cx| {
            crate::side::changes::Changes::with_source(
                Some("child-a".into()),
                crate::side::Place::Here(Err("stale".into())),
                nexus_workbench::changes_source::ChangesSource::Branch,
                false,
                window,
                cx,
            )
        });
        let comment = nexus_workbench::diff_comment::DiffComment {
            id: "c2".into(),
            path: "src/lib.rs".into(),
            range: "line 1".into(),
            quote: "x".into(),
            text: "stale".into(),
        };
        workspace.on_changes_event(
            &stale,
            &crate::side::changes::ChangesEvent::Comment(comment.clone()),
            window,
            cx,
        );
        assert!(!workspace.code_state.diff_comments.contains_key("child-a"));
        assert!(!workspace.code_state.diff_comments.contains_key("nav-test"));
        let gen_stale = workspace.code_state.compare.previews.generation();
        workspace.on_changes_event(&stale, &crate::side::changes::ChangesEvent::Committed, window, cx);
        assert_eq!(workspace.code_state.compare.previews.generation(), gen_stale);

        // "Back to session" restores the parent's own Changes pane.
        workspace.clear_selected_compare_diff(window, cx);
        assert!(workspace.selected_compare_diff_child().is_none());
        let parent = workspace.side.session_changes().expect("parent pane");

        // Clicking a parent diff chip (`focus_changes`) clears any active attempt preview.
        workspace.review_subsession_diff("child-a".into(), window, cx);
        assert_eq!(workspace.selected_compare_diff_child(), Some("child-a"));
        workspace.on_changes_event(
            &parent,
            &crate::side::changes::ChangesEvent::Comment(comment),
            window,
            cx,
        );
        assert!(!workspace.code_state.diff_comments.contains_key("nav-test"));
        workspace.on_changes_event(&parent, &crate::side::changes::ChangesEvent::Committed, window, cx);
        assert!(workspace.code_state.compare.previews.generation() > gen_stale);
        workspace.focus_changes(nexus_workbench::changes_source::ChangesSource::Branch, None, window, cx);
        assert!(workspace.selected_compare_diff_child().is_none());

        // Navigating away from the parent clears the preview when side pane updates.
        workspace.review_subsession_diff("child-a".into(), window, cx);
        assert_eq!(workspace.selected_compare_diff_child(), Some("child-a"));
        workspace.open_code("other-parent", window, cx);
        workspace.pick_tool(crate::workspace::side_pane::Tool::Changes, window, cx);
        assert!(workspace.code_state.compare.selected_diff.is_none());
    });
    cx.run_until_parked();
}
