//! A subsession's work back into its parent, from the desktop (board P4, and P1 steps 5-6): merge it into the branch
//! where the parent works, review its branch's diff, discard it, keep one attempt of a fan-out, or stop the attempts
//! still working. The core does the git and the archive (`nexus_workbench::linked::merge`, through
//! `wb_subsession_merge`, `wb_subsession_merge_preview`, `wb_subsession_keep_checked`, `wb_subsession_keep_undo`,
//! `wb_subsession_discard`, `wb_subsession_compare`, and `wb_subsession_discard_group`), on the session's own host. What the
//! person reads after is a note over the composer, and a discard's notice offers Undo, as any archive does
//! (`archive.rs`). The words are plain functions below, with tests.

use std::collections::{HashMap, HashSet};

use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_core::notice::{self, archived_text};
use nexus_workbench::changes_source::ChangesSource;
use nexus_workbench::event::{PermissionMode, ThreadSummary};
use nexus_workbench::linked::compare::{CompareParent, CompareStartedResult, DiscardedGroup, PROJECT_FEATURE};
use nexus_workbench::linked::merge::{
    KeepUndo, KeptChecked, MergeOutcome, MergePreview, MergePreviewStatus, UndoneKeep, is_stale_head_error,
};
use serde_json::{Value, json};

use super::compare_card::rules::{AttemptState, active_keeps_from_blocks, apply_runtime_state, matching_active_keep};
use super::compare_picker::{
    ComparePickerState, PreviewKey, PreviewLoad, SelectedDiff, checked_keep_supported, compare_supported,
    render_picker, render_selected_diff,
};
use super::notice_host::NoticeDo;
use super::overlay::{Overlay, OverlaySlot};
use super::{View, Workspace};
use crate::palette::Palette;

/// How many conflicting paths a note names before "and N more".
const PATHS_NAMED: usize = 3;

/// The paths a conflict names: "a.rs, b.rs and c.rs", or the first few "and 4 more".
pub(super) fn paths_text(paths: &[String]) -> String {
    let named: Vec<&str> = paths.iter().take(PATHS_NAMED).map(String::as_str).collect();
    let more = paths.len().saturating_sub(PATHS_NAMED);
    match (named.as_slice(), more) {
        ([], _) => String::new(),
        ([one], 0) => (*one).to_string(),
        (named, 0) => {
            let (last, rest) = named.split_last().map_or(("", &[][..]), |(last, rest)| (*last, rest));
            format!("{} and {last}", rest.join(", "))
        }
        (named, more) => format!("{} and {more} more", named.join(", ")),
    }
}

/// What the person reads after a merge of subsession `title`.
pub(super) fn merge_note(title: &str, outcome: &MergeOutcome) -> String {
    match outcome {
        MergeOutcome::Merged { into, .. } => format!("Merged \u{201c}{title}\u{201d} into {into}."),
        MergeOutcome::UpToDate { into, .. } => format!("{into} already has everything \u{201c}{title}\u{201d} did."),
        MergeOutcome::Conflict { into, paths, .. } => format!(
            "Couldn\u{2019}t merge \u{201c}{title}\u{201d}: it conflicts with {into} in {}. The merge was undone, so {into} is as it was.",
            paths_text(paths)
        ),
    }
}

/// What the person reads when the merge was refused before git ran: the core says why.
pub(super) fn refused_note(title: &str, error: &str) -> String {
    format!("Couldn\u{2019}t merge \u{201c}{title}\u{201d}: {error}")
}

impl Workspace {
    /// The title the app shows for session `id`, else a stand-in.
    fn subsession_title(&self, id: &str) -> String {
        self.session_by_id(id)
            .map_or_else(|| "the subsession".to_string(), |session| session.title.clone())
    }

    /// Calls `call` on subsession `child`'s host, then hands the answer to `then` while the same screen shows.
    fn subsession_call(
        &mut self,
        call: &'static str,
        child: String,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Result<Value, String>, &mut Context<Self>) + 'static,
    ) {
        let Some(runs) = self.runs(&child) else {
            self.refuse_read_only(cx);
            return;
        };
        let scope = self.code_scope.clone();
        let answer = runs.call(call, json!({ "threadId": child }));
        cx.spawn(async move |this, cx| {
            let answer = answer
                .await
                .unwrap_or_else(|_| Err("The command's answer was lost. Read the session before retrying.".into()));
            if let Err(error) = this.update(cx, |this, cx| {
                if this.code_scope != scope {
                    return;
                }
                then(this, answer, cx);
                this.refresh_code(cx);
                cx.notify();
            }) {
                log::warn!("subsession {call}: {error}");
            }
        })
        .detach();
    }

    /// Merge into this branch: subsession `child`'s branch into the branch where its parent works.
    pub(super) fn merge_subsession(&mut self, child: String, cx: &mut Context<Self>) {
        let title = self.subsession_title(&child);
        self.subsession_call("wb_subsession_merge", child, cx, move |this, answer, cx| {
            match answer.and_then(|value| serde_json::from_value::<MergeOutcome>(value).map_err(|e| e.to_string())) {
                Ok(outcome) => this.composer.set_note(Some(merge_note(&title, &outcome).into()), cx),
                Err(error) => this.composer.pass_note(refused_note(&title, &error), cx),
            }
        });
    }

    /// Discard: stop subsession `child` if it runs, then archive it, with Undo. Its branch stays for the cleanup rules.
    pub(super) fn discard_subsession(&mut self, child: String, cx: &mut Context<Self>) {
        let title = self.subsession_title(&child);
        let id = child.clone();
        self.subsession_call(
            "wb_subsession_discard",
            child,
            cx,
            move |this, answer, cx| match answer {
                Ok(_) => {
                    this.show_notice(
                        archived_text(&[title]),
                        Some(("Undo", NoticeDo::Restore(vec![id]))),
                        notice::UNDO,
                        cx,
                    );
                }
                Err(error) => this
                    .composer
                    .pass_note(format!("Couldn\u{2019}t discard \u{201c}{title}\u{201d}: {error}"), cx),
            },
        );
    }

    /// Review diff: show subsession `child`'s branch (and uncommitted changes) against its base in the right-hand
    /// Changes side pane without leaving the open parent conversation. Falls back to opening `child` when no parent
    /// session is open or `child`'s location is not loaded in memory.
    pub(super) fn review_subsession_diff(&mut self, child: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(parent_id) = (match &self.view {
            View::Code(view) if view.id != child => Some(view.id.clone()),
            _ => None,
        }) else {
            self.open_code(&child, window, cx);
            self.focus_changes(ChangesSource::Branch, None, window, cx);
            return;
        };
        self.validate_selected_diff();
        let Some((worktree, machine)) = self.active_attempt(&parent_id, &child) else {
            return;
        };
        let path = worktree.path.clone();
        let branch = worktree.branch.clone();
        let machine = machine.map(str::to_owned);
        let Some((place, label)) = self.compare_attempt_place(&child) else {
            self.open_code(&child, window, cx);
            self.focus_changes(ChangesSource::Branch, None, window, cx);
            return;
        };
        let can_commit = self.runs(&child).is_some();
        let refusal = self.account_control_reason();
        let already_showing = self.side.showing(super::side_pane::Tool::Changes);
        if let Some(selected) = self.code_state.compare.selected_diff.as_mut()
            && selected.parent_id == parent_id
            && selected.child_id == child
        {
            selected.label = label;
            let changes = selected.changes.clone();
            changes.update(cx, |changes, cx| {
                changes.set_can_commit(can_commit, cx);
                changes.set_write_refusal(refusal, cx);
                if already_showing {
                    changes.refresh(cx);
                } else {
                    changes.focus(ChangesSource::Branch, None, cx);
                }
            });
            self.pick_tool(super::side_pane::Tool::Changes, window, cx);
            self.notify_code_view(cx);
            cx.notify();
            return;
        }
        let changes = cx.new(|cx| {
            crate::side::changes::Changes::with_source(
                Some(child.clone()),
                place,
                ChangesSource::Branch,
                can_commit,
                window,
                cx,
            )
        });
        changes.update(cx, |changes, cx| changes.set_write_refusal(refusal, cx));
        let sub = cx.subscribe_in(&changes, window, Self::on_changes_event);
        // Replacing `selected_diff` drops the previous attempt's `Changes` entity and cancels any in-flight load.
        self.code_state.compare.selected_diff = Some(SelectedDiff {
            path,
            branch,
            machine,
            parent_id,
            child_id: child.clone(),
            label,
            changes,
            _sub: sub,
        });
        self.pick_tool(super::side_pane::Tool::Changes, window, cx);
        if !self.side.showing(super::side_pane::Tool::Changes) {
            self.code_state.compare.selected_diff = None;
            self.open_code(&child, window, cx);
            self.focus_changes(ChangesSource::Branch, None, window, cx);
            return;
        }
        self.notify_code_view(cx);
        cx.notify();
    }

    fn active_attempt(&self, parent: &str, child: &str) -> Option<(&nexus_workbench::event::Worktree, Option<&str>)> {
        if !matches!(&self.view, View::Code(view) if view.id == parent)
            || self.session_by_id(parent).is_some_and(|s| s.archived || s.settled)
        {
            return None;
        }
        let session = self.session_by_id(child)?;
        let summary = session.linked.as_deref()?;
        if summary.parent_thread_id.as_deref() != Some(parent)
            || session.archived
            || session.settled
            || summary.dormant()
        {
            return None;
        }
        let worktree = summary.worktree.as_ref().filter(|w| !w.removed && !w.path.is_empty())?;
        Some((worktree, session.machine.as_deref()))
    }

    /// Drop a stale pane and its subscription before handling any more commands from it.
    pub(super) fn validate_selected_diff(&mut self) {
        if let Some(selection) = &self.code_state.compare.selected_diff
            && self
                .active_attempt(&selection.parent_id, &selection.child_id)
                .is_none_or(|(worktree, machine)| {
                    worktree.path != selection.path
                        || worktree.branch != selection.branch
                        || machine != selection.machine.as_deref()
                })
        {
            self.code_state.compare.selected_diff = None;
        }
    }

    /// Resolves a subsession's diff `Place` and header label purely from in-memory session state (no store reads on the
    /// UI thread).
    fn compare_attempt_place(&self, child: &str) -> Option<(crate::side::Place, String)> {
        let session = self.session_by_id(child)?;
        let agent = super::code_dock::agent_name(session.agent);
        let label = match session.model.as_deref() {
            Some(model) if !model.trim().is_empty() => format!("{agent} \u{00b7} {}", crate::code::model_label(model)),
            _ if !session.title.trim().is_empty() => format!("{agent} \u{00b7} {}", session.title.trim()),
            _ => agent.to_string(),
        };
        if let Some(machine) = session
            .machine
            .clone()
            .or_else(|| self.machine_source.machine_of(child))
        {
            return Some((
                crate::side::Place::Server(crate::side::server::ServerPlace {
                    machines: self.machine_source.clone(),
                    machine,
                    thread: Some(child.to_string()),
                    project: None,
                }),
                label,
            ));
        }
        let worktree = session.linked.as_deref()?.worktree.as_ref()?;
        let folder = if worktree.removed {
            Err("This session\u{2019}s worktree was removed.".into())
        } else {
            Ok(crate::code::SessionFolder {
                path: worktree.path.clone().into(),
                base: Some(worktree.base.clone()),
            })
        };
        Some((crate::side::Place::Here(folder), label))
    }

    /// Returns the Changes side pane to the open parent session's own diff.
    pub(super) fn clear_selected_compare_diff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.code_state.compare.selected_diff.take().is_none() {
            return;
        }
        if self.side.showing(super::side_pane::Tool::Changes) {
            self.pick_tool(super::side_pane::Tool::Changes, window, cx);
        }
        self.notify_code_view(cx);
        cx.notify();
    }

    /// The attempt id currently displayed in the parent session's Changes side pane, if visible.
    pub(super) fn selected_compare_diff_child(&self) -> Option<&str> {
        if !self.side.showing(super::side_pane::Tool::Changes) {
            return None;
        }
        let View::Code(view) = &self.view else {
            return None;
        };
        self.code_state
            .compare
            .active_diff_for(&view.id)
            .map(|selected| selected.child_id.as_str())
    }

    /// Renders the currently selected attempt's diff pane when it belongs to the open parent session.
    pub(super) fn render_selected_compare_diff(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let View::Code(view) = &self.view else {
            return None;
        };
        let selected = self.code_state.compare.active_diff_for(&view.id)?;
        Some(render_selected_diff(selected, palette, cx))
    }

    /// Stop all: every attempt in `ids` that still works. Each stops as its own Stop does.
    pub(super) fn stop_subsessions(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        for id in ids {
            match self.runs(&id) {
                Some(runs) => runs.stop(id),
                None => self.refuse_read_only(cx),
            }
        }
        cx.notify();
    }

    fn compare_project(&self) -> Option<&str> {
        let form = &self.code_form;
        if !matches!(self.view, View::NewCode)
            || form.review.on
            || form.provider.is_some()
            || form.mode == PermissionMode::Plan
            || nexus_workbench::local_acp::require_builtin(form.agent).is_err()
        {
            return None;
        }
        let id = super::run_place::start_project_id(self)?;
        let project = self
            .projects
            .iter()
            .find(|project| project.id == id && !project.empty_workspace)?;
        if project
            .machine
            .as_deref()
            .is_some_and(|machine| !crate::machines::get().has_feature(machine, PROJECT_FEATURE))
        {
            return None;
        }
        Some(id)
    }

    pub(super) fn open_project_compare(&mut self, prompt: String, cx: &mut Context<Self>) {
        let Some(id) = self.compare_project().map(str::to_owned) else {
            return;
        };
        if !self.draft.is_empty() {
            self.composer
                .pass_note("Remove attachments to compare a text prompt.", cx);
            return;
        }
        if self.start_blocked(cx) {
            let note = self.blocked_send_note(cx);
            self.composer.pass_note(note, cx);
            return;
        }
        let new = self.new_session(id.clone(), String::new(), Default::default());
        let (rows, ready) = self.compare_picker_rows(new.via, cx);
        let mut state = ComparePickerState::new(id, prompt, true, rows, ready);
        state.new_parent = Some(CompareParent {
            project_id: new.project_id,
            agent: new.agent,
            model: new.model,
            via: new.via,
            permission_mode: self.code_form.mode,
            effort: new.effort,
        });
        self.open_overlay(Overlay::ComparePicker(state));
        if !ready {
            self.refresh_picker_harness(cx);
        }
        cx.notify();
    }

    /// Whether the current project or session offers a comparison.
    pub(super) fn compare_offered(&self) -> bool {
        if matches!(self.view, View::NewCode) {
            return self.compare_project().is_some_and(|id| self.runs(id).is_some());
        }
        let Some(session) = self.code_session() else {
            return false;
        };
        self.runs(&session.id).is_some()
            && session.orchestration
            && session.mode != PermissionMode::Plan
            && !session.at_depth_limit
            && !session.side_chat
            && !session.archived
            && !session.settled
            && !session.saved_provider
            && !session.review
            && compare_supported(session.machine.as_deref())
    }

    /// Opens the Compare models picker for `prompt` (either from the composer menu or a message hover action).
    pub(super) fn open_compare_picker(
        &mut self,
        parent_id: String,
        prompt: String,
        from_composer: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.session_by_id(&parent_id) else {
            return;
        };
        if !compare_supported(session.machine.as_deref()) {
            return;
        }
        let parent_via = session.via;
        let (rows, ready) = self.compare_picker_rows(parent_via, cx);
        let state = ComparePickerState::new(parent_id, prompt, from_composer, rows, ready);
        self.open_overlay(Overlay::ComparePicker(state));
        if !ready {
            self.refresh_picker_harness(cx);
        }
        cx.notify();
    }

    pub(super) fn retry_compare_picker(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self
            .overlay
            .compare_picker_mut()
            .filter(|state| !state.ready && !state.launching)
        {
            state.error = None;
            self.refresh_picker_harness(cx);
            cx.notify();
        }
    }

    /// Discovery can deliver several snapshots while the picker is open.
    pub(super) fn refresh_compare_picker_rows(&mut self, cx: &App) {
        let Some(state) = self.overlay.compare_picker().filter(|s| !s.launching) else {
            return;
        };
        let Some(parent_via) = state
            .new_parent
            .as_ref()
            .map(|p| p.via)
            .or_else(|| self.session_by_id(&state.parent_id).map(|s| s.via))
        else {
            return;
        };
        let (rows, ready) = self.compare_picker_rows(parent_via, cx);
        let error = (!ready)
            .then(|| self.picker_harness_error().map(str::to_owned))
            .flatten();
        if let Some(state) = self.overlay.compare_picker_mut() {
            state.apply_catalog(rows, ready, error);
        }
    }

    pub(super) fn close_compare_picker(&mut self, cx: &mut Context<Self>) {
        if self.overlay.compare_picker().is_some_and(|state| state.launching) {
            return;
        }
        if self.overlay.close_compare_picker().is_some() {
            cx.notify();
        }
    }

    pub(super) fn step_compare_picker(&mut self, ix: usize, delta: i32, cx: &mut Context<Self>) {
        if let Some(state) = self.overlay.compare_picker_mut() {
            if delta > 0 {
                state.increment(ix);
            } else {
                state.decrement(ix);
            }
            cx.notify();
        }
    }

    pub(super) fn toggle_compare_picker_row(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(state) = self.overlay.compare_picker_mut() {
            state.toggle(ix);
            cx.notify();
        }
    }

    pub(super) fn render_compare_picker(&self, palette: Palette, cx: &mut Context<Workspace>) -> Option<AnyElement> {
        let state = self.overlay.compare_picker()?;
        Some(render_picker(state, palette, cx))
    }

    pub(super) fn submit_compare_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.overlay.compare_picker_mut() else {
            return;
        };
        if !state.can_submit() {
            return;
        }
        let parent_id = state.parent_id.clone();
        let prompt = state.prompt.clone();
        let from_composer = state.from_composer;
        let request_id = state.request_id.clone();
        let creating = state.new_parent.is_some();
        let payload = state.payload();
        if creating && self.compare_project() != Some(&parent_id) {
            self.close_compare_picker(cx);
            return;
        }
        let Some(runs) = self.runs(&parent_id) else {
            let note = self.read_only_note();
            if let Some(state) = self.overlay.compare_picker_mut() {
                state.error = Some(note.to_string());
            }
            cx.notify();
            return;
        };
        if let Some(state) = self.overlay.compare_picker_mut() {
            state.launching = true;
            state.error = None;
        }
        let scope = self.code_scope.clone();
        let answer = runs.call("wb_subsession_compare", payload);
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await.unwrap_or_else(|_| {
                Err("The command\u{2019}s answer was lost. Check the session before retrying.".into())
            });
            if let Err(error) = this.update_in(cx, |this, window, cx| {
                if this.code_scope != scope {
                    return;
                }
                let current = this
                    .overlay
                    .compare_picker()
                    .is_some_and(|state| state.matches_launch(&parent_id, &request_id));
                match answer.and_then(|v| serde_json::from_value::<CompareStartedResult>(v).map_err(|e| e.to_string()))
                {
                    Ok(result) => {
                        if current {
                            this.overlay.close_compare_picker();
                        }
                        if current
                            && from_composer
                            && (if creating {
                                this.compare_project() == Some(&parent_id)
                            } else {
                                this.code_session().is_some_and(|session| session.id == parent_id)
                            })
                            && this.composer.text.read(cx).value().trim() == prompt.trim()
                        {
                            let submitted = this.draft_submission(cx);
                            this.composer.edit(cx, |composer, _| composer.note = None);
                            this.composer
                                .text
                                .update(cx, |state, cx| state.set_value("", window, cx));
                            this.composer.edit(cx, |composer, _| composer.empty = true);
                            this.draft_submitted(submitted, window, cx);
                            if creating
                                && let Some(id) = result.attempts.first().and_then(|a| a.parent_thread_id.as_deref())
                            {
                                this.code_form.api_once = false;
                                this.open_code(id, window, cx);
                            }
                        }
                        this.code_state.compare.previews.invalidate_all();
                        this.refresh_code(cx);
                    }
                    Err(error) => {
                        if current && let Some(state) = this.overlay.compare_picker_mut() {
                            state.launching = false;
                            state.error = Some(error);
                            this.refresh_compare_picker_rows(cx);
                        }
                    }
                }
                cx.notify();
            }) {
                log::warn!("wb_subsession_compare: {error}");
            }
        })
        .detach();
        cx.notify();
    }

    /// Fetches `wb_subsession_merge_preview` for `Done` and `Kept` attempts visible in the open Code session whenever
    /// parent or child revision changes. Never runs inside `render`, and drops stale async replies.
    pub(super) fn refresh_compare_previews(&mut self, cx: &mut Context<Self>) {
        let View::Code(view) = &self.view else {
            return;
        };
        let parent_id = view.id.clone();
        let parent_last_seq = view.last_seq;
        let Some(parent) = self.session_by_id(&parent_id) else {
            return;
        };
        if !checked_keep_supported(parent.machine.as_deref()) {
            return;
        }
        let parent_updated_at = parent.updated_at;
        let parent_dormant = parent.archived || parent.settled;
        let active_keeps = active_keeps_from_blocks(&view.blocks);
        let active_keep_count = active_keeps.len();
        let cards = super::compare_card::visible_fan_outs(self);
        let by_id: HashMap<String, ThreadSummary> = super::compare_card::own_subsessions(self, &parent_id)
            .into_iter()
            .map(|summary| (summary.id.clone(), summary.clone()))
            .collect();
        let mut needed: HashSet<String> = HashSet::new();
        for mut card in cards {
            let keeping_child = self.code_state.compare.keeping.get(&card.group).cloned();
            let active_keep = matching_active_keep(&card, &active_keeps);
            apply_runtime_state(&mut card, keeping_child.as_deref(), active_keep);
            for attempt in card.attempts {
                let wants_preview = match attempt.state {
                    AttemptState::Done | AttemptState::Keeping => attempt.branch.is_some() || attempt.summary.is_none(),
                    AttemptState::Kept => true,
                    AttemptState::Failed | AttemptState::Stopped => attempt.summary.is_none(),
                    _ => false,
                };
                if wants_preview {
                    needed.insert(attempt.id);
                }
            }
        }
        self.code_state.compare.previews.retain_only(&needed);
        let generation = self.code_state.compare.previews.generation();
        let scope = self.code_scope.clone();
        for child_id in needed {
            let Some(child) = by_id.get(&child_id) else {
                continue;
            };
            let key = PreviewKey {
                parent_updated_at,
                parent_last_seq,
                parent_dormant,
                child_updated_at: child.updated_at,
                child_status: child.status,
                child_dormant: child.dormant(),
                active_keep_count,
                generation,
            };
            if !self.code_state.compare.previews.begin(&child_id, key.clone()) {
                continue;
            }
            // A new preview requires a new confirmation, even if the number of files stayed the same.
            self.code_state.compare.confirm_commit.retain(|_, id| id != &child_id);
            let Some(runs) = self.runs(&child_id) else {
                self.code_state
                    .compare
                    .previews
                    .finish(&child_id, &key, Err("Session is read-only.".into()));
                continue;
            };
            let answer = runs.call("wb_subsession_merge_preview", json!({ "threadId": child_id }));
            let scope = scope.clone();
            cx.spawn(async move |this, cx| {
                let answer = answer
                    .await
                    .unwrap_or_else(|_| Err("Merge preview answer was lost.".into()))
                    .and_then(|value| serde_json::from_value::<MergePreview>(value).map_err(|e| e.to_string()));
                if let Err(error) = this.update(cx, |this, cx| {
                    if this.code_scope != scope {
                        return;
                    }
                    if this.code_state.compare.previews.finish(&child_id, &key, answer) {
                        this.notify_compare_cards(cx);
                    }
                }) {
                    log::warn!("wb_subsession_merge_preview: {error}");
                }
            })
            .detach();
        }
    }

    /// Invalidates cached merge previews and re-fetches them when the open Code view has visible compare cards.
    pub(super) fn force_refresh_compare_previews(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.view, View::Code(_)) {
            return;
        }
        if super::compare_card::visible_fan_outs(self).is_empty() {
            return;
        }
        self.code_state.compare.previews.invalidate_all();
        self.refresh_compare_previews(cx);
        self.notify_compare_cards(cx);
    }

    fn notify_compare_cards(&mut self, cx: &mut Context<Self>) {
        super::compare_card::remeasure_changed(self);
        self.notify_code_view(cx);
    }

    pub(super) fn cancel_commit_confirm(&mut self, group: &str, cx: &mut Context<Self>) {
        if self.code_state.compare.confirm_commit.remove(group).is_some() {
            self.notify_compare_cards(cx);
        }
    }

    /// Checked "Keep this one": opens the inline commit prompt for `ChildUncommitted`, otherwise calls
    /// `wb_subsession_keep_checked` with the reviewed heads. Never falls back to legacy `wb_subsession_keep`.
    pub(super) fn keep_compare_attempt(
        &mut self,
        group: String,
        child: String,
        commit_uncommitted: bool,
        cx: &mut Context<Self>,
    ) {
        if self.code_state.compare.keeping.contains_key(&group) {
            return;
        }
        let machine = self.session_by_id(&child).and_then(|s| s.machine.as_deref());
        if !checked_keep_supported(machine) {
            self.composer
                .pass_note(super::compare_card::rules::UPDATE_HOST_TO_KEEP, cx);
            return;
        }
        let preview = match self.code_state.compare.previews.get(&child) {
            Some(PreviewLoad::Ready(preview)) => preview.clone(),
            _ => {
                self.refresh_compare_previews(cx);
                return;
            }
        };
        if matches!(preview.status, MergePreviewStatus::ChildUncommitted { .. }) && !commit_uncommitted {
            self.code_state.compare.confirm_commit.insert(group, child);
            self.notify_compare_cards(cx);
            return;
        }
        let (Some(expected_parent_head), Some(expected_parent_branch), Some(expected_child_head)) =
            (preview.parent_head, preview.parent_branch, preview.child_head)
        else {
            self.refresh_compare_previews(cx);
            return;
        };
        let Some(runs) = self.runs(&child) else {
            self.refuse_read_only(cx);
            return;
        };
        let title = self.subsession_title(&child);
        self.code_state.compare.confirm_commit.remove(&group);
        self.code_state.compare.keeping.insert(group.clone(), child.clone());
        let scope = self.code_scope.clone();
        let mut payload = json!({
            "threadId": child,
            "expectedParentBranch": expected_parent_branch,
            "expectedParentHead": expected_parent_head,
            "expectedChildHead": expected_child_head,
            "commitUncommitted": commit_uncommitted,
        });
        if let Some(snapshot) = preview.child_snapshot {
            payload["expectedChildSnapshot"] = Value::String(snapshot);
        }
        let answer = runs.call("wb_subsession_keep_checked", payload);
        cx.spawn(async move |this, cx| {
            let answer = answer
                .await
                .unwrap_or_else(|_| Err("The command\u{2019}s answer was lost. Read the session before retrying.".into()));
            if let Err(error) = this.update(cx, |this, cx| {
                if this.code_scope != scope {
                    return;
                }
                this.code_state.compare.keeping.remove(&group);
                this.code_state.compare.previews.invalidate_all();
                match answer.and_then(|value| serde_json::from_value::<KeptChecked>(value).map_err(|e| e.to_string())) {
                    Ok(kept) => {
                        let mut note = merge_note(&title, &kept.merge);
                        if !kept.discard_errors.is_empty() {
                            note.push_str(&format!(
                                " ({} sibling {} could not be archived.)",
                                kept.discard_errors.len(),
                                if kept.discard_errors.len() == 1 { "row" } else { "rows" }
                            ));
                        }
                        this.composer.set_note(Some(note.into()), cx);
                        if let Some(undo) = kept.undo {
                            this.show_notice(
                                format!("Kept \u{201c}{title}\u{201d}."),
                                Some(("Undo", NoticeDo::UndoCompareKeep { undo, title })),
                                notice::UNDO,
                                cx,
                            );
                        }
                    }
                    Err(error) if is_stale_head_error(&error) => {
                        this.composer.pass_note(
                            "The branch or the files changed since preview. Previews refreshed \u{2014} review and try again.",
                            cx,
                        );
                    }
                    Err(error) => this.composer.pass_note(refused_note(&title, &error), cx),
                }
                this.refresh_code(cx);
                cx.notify();
            }) {
                log::warn!("wb_subsession_keep_checked: {error}");
            }
        })
        .detach();
        self.notify_compare_cards(cx);
    }

    /// Calls `wb_subsession_keep_undo` to revert a kept merge commit and restore discarded siblings.
    pub(super) fn undo_compare_keep(&mut self, undo: KeepUndo, title: String, cx: &mut Context<Self>) {
        let key = undo.group.clone().unwrap_or_else(|| undo.child.clone());
        if self.code_state.compare.undoing.contains(&key) {
            return;
        }
        let Some(runs) = self.runs(&undo.child) else {
            self.refuse_read_only(cx);
            return;
        };
        self.code_state.compare.undoing.insert(key.clone());
        let scope = self.code_scope.clone();
        let mut payload = json!({ "threadId": undo.child, "beforeHead": undo.before_head });
        if let Some(commit) = undo.merge_commit {
            payload["mergeCommit"] = Value::String(commit);
        }
        let answer = runs.call("wb_subsession_keep_undo", payload);
        cx.spawn(async move |this, cx| {
            let answer = answer.await.unwrap_or_else(|_| {
                Err("The command\u{2019}s answer was lost. Read the session before retrying.".into())
            });
            if let Err(error) = this.update(cx, |this, cx| {
                if this.code_scope != scope {
                    return;
                }
                this.code_state.compare.undoing.remove(&key);
                this.code_state.compare.previews.invalidate_all();
                match answer.and_then(|value| serde_json::from_value::<UndoneKeep>(value).map_err(|e| e.to_string())) {
                    Ok(undone) => {
                        let mut note = format!("Undid keep of \u{201c}{title}\u{201d} into {}.", undone.into);
                        if !undone.restore_errors.is_empty() {
                            note.push_str(&format!(
                                " ({} sibling {} could not be restored.)",
                                undone.restore_errors.len(),
                                if undone.restore_errors.len() == 1 {
                                    "row"
                                } else {
                                    "rows"
                                }
                            ));
                        }
                        this.composer.set_note(Some(note.into()), cx);
                    }
                    Err(error) => this
                        .composer
                        .pass_note(format!("Couldn\u{2019}t undo \u{201c}{title}\u{201d}: {error}"), cx),
                }
                this.refresh_code(cx);
                cx.notify();
            }) {
                log::warn!("wb_subsession_keep_undo: {error}");
            }
        })
        .detach();
        self.notify_compare_cards(cx);
    }

    /// Calls `wb_subsession_discard_group` (serialized with keep/undo) and offers one Undo-archive toast.
    pub(super) fn discard_compare_group(&mut self, parent_id: String, group_id: String, cx: &mut Context<Self>) {
        if self.code_state.compare.discarding.contains(&group_id)
            || self.code_state.compare.keeping.contains_key(&group_id)
        {
            return;
        }
        let Some(runs) = self.runs(&parent_id) else {
            self.refuse_read_only(cx);
            return;
        };
        self.code_state.compare.discarding.insert(group_id.clone());
        let scope = self.code_scope.clone();
        let payload = json!({ "threadId": parent_id, "groupId": group_id });
        let answer = runs.call("wb_subsession_discard_group", payload);
        cx.spawn(async move |this, cx| {
            let answer = answer.await.unwrap_or_else(|_| {
                Err("The command\u{2019}s answer was lost. Read the session before retrying.".into())
            });
            if let Err(error) = this.update(cx, |this, cx| {
                if this.code_scope != scope {
                    return;
                }
                this.code_state.compare.discarding.remove(&group_id);
                this.code_state.compare.confirm_commit.remove(&group_id);
                this.code_state.compare.previews.invalidate_all();
                match answer
                    .and_then(|value| serde_json::from_value::<DiscardedGroup>(value).map_err(|e| e.to_string()))
                {
                    Ok(done) => {
                        if !done.discarded.is_empty() {
                            let titles: Vec<String> =
                                done.discarded.iter().map(|id| this.subsession_title(id)).collect();
                            this.show_notice(
                                archived_text(&titles),
                                Some(("Undo", NoticeDo::Restore(done.discarded))),
                                notice::UNDO,
                                cx,
                            );
                        }
                        if !done.discard_errors.is_empty() {
                            this.composer.pass_note(
                                format!(
                                    "Couldn\u{2019}t discard {} attempt{}.",
                                    done.discard_errors.len(),
                                    if done.discard_errors.len() == 1 { "" } else { "s" }
                                ),
                                cx,
                            );
                        }
                    }
                    Err(error) => this
                        .composer
                        .pass_note(format!("Couldn\u{2019}t discard attempts: {error}"), cx),
                }
                this.refresh_code(cx);
                cx.notify();
            }) {
                log::warn!("wb_subsession_discard_group: {error}");
            }
        })
        .detach();
        self.notify_compare_cards(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{MergeOutcome, merge_note, paths_text, refused_note};

    fn paths(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_string()).collect()
    }

    #[test]
    fn a_conflict_names_a_few_paths_then_how_many_more() {
        assert_eq!(paths_text(&paths(&["a.rs"])), "a.rs");
        assert_eq!(paths_text(&paths(&["a.rs", "b.rs"])), "a.rs and b.rs");
        assert_eq!(paths_text(&paths(&["a.rs", "b.rs", "c.rs"])), "a.rs, b.rs and c.rs");
        assert_eq!(paths_text(&paths(&["a", "b", "c", "d", "e"])), "a, b, c and 2 more");
    }

    #[test]
    fn each_outcome_reads_as_what_happened_to_the_parents_branch() {
        let merged = MergeOutcome::Merged {
            branch: "nexus/fix-a1b2".into(),
            into: "main".into(),
            commit: "abc".into(),
        };
        assert_eq!(
            merge_note("Fix it", &merged),
            "Merged \u{201c}Fix it\u{201d} into main."
        );
        let same = MergeOutcome::UpToDate {
            branch: "nexus/fix-a1b2".into(),
            into: "main".into(),
        };
        assert_eq!(
            merge_note("Fix it", &same),
            "main already has everything \u{201c}Fix it\u{201d} did."
        );
        let conflict = MergeOutcome::Conflict {
            branch: "nexus/fix-a1b2".into(),
            into: "main".into(),
            paths: paths(&["src/totals.rs"]),
        };
        assert_eq!(
            merge_note("Fix it", &conflict),
            "Couldn\u{2019}t merge \u{201c}Fix it\u{201d}: it conflicts with main in src/totals.rs. The merge was undone, \
             so main is as it was."
        );
        assert_eq!(
            refused_note("Fix it", "The parent's agent is in a turn."),
            "Couldn\u{2019}t merge \u{201c}Fix it\u{201d}: The parent's agent is in a turn."
        );
    }
}
