//! Atomic, person-started multi-agent comparison fan-out (`wb_subsession_compare`) and serialized group discard
//! (`wb_subsession_discard_group`).
//!
//! Every attempt in a comparison starts from one pinned commit resolved from the parent session's checked-out branch
//! `HEAD` (never the repository default branch). All attempts are validated under one `trees` lock before any row is
//! inserted, and person-started compare attempts never arm `result_resume` or deliver automatic turns back to the
//! parent agent.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::merge::{SiblingError, dormant_word, merging, plural_files};
use super::{
    AdmitOptions, ChildAdmission, Link, MAX_KEY, MAX_PROMPT, OrchCode, OrchError, SPAWNED_BY_PERSON, StartChild,
    keyed_id, refuse, results,
};
use crate::event::{CompareStarted, Effort, NoticeKind, SessionAgent, ThreadSummary};
use crate::store::ThreadRecord;
use crate::{UpdateActivity, Workbench, git, short_id};

/// Host feature advertised when person-started comparisons are supported.
pub const FEATURE: &str = "person-compare";

/// The host can atomically create a quiet parent in the selected project.
pub const PROJECT_FEATURE: &str = "project-compare";

/// Settings for a new parent on the project's checked-out branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompareParent {
    pub project_id: String,
    pub agent: SessionAgent,
    pub model: Option<String>,
    pub permission_mode: crate::event::PermissionMode,
    pub effort: Option<Effort>,
    pub via: crate::event::Via,
}

/// Minimum number of attempts in one comparison.
pub const MIN_ATTEMPTS: usize = 2;

/// Maximum number of attempts in one comparison.
pub const MAX_ATTEMPTS: usize = 4;

/// Prefix shared by `group_id` values created by [`Workbench::start_compare`].
pub const GROUP_PREFIX: &str = "cmp_";

/// Whether `summary` is an attempt of a person-started comparison whose results stay with the person instead of
/// waking the parent agent.
pub(crate) fn is_person_compare(summary: &ThreadSummary) -> bool {
    summary.spawned_by.as_deref() == Some(SPAWNED_BY_PERSON)
        && summary
            .group_id
            .as_deref()
            .is_some_and(|group| group.starts_with(GROUP_PREFIX))
}

/// One requested attempt in [`CompareArgs`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareAttemptSpec {
    pub agent: SessionAgent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<Effort>,
}

/// Request to start 2 to 4 isolated comparison attempts under `thread_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareArgs {
    pub thread_id: String,
    pub prompt: String,
    pub attempts: Vec<CompareAttemptSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
}

/// Started comparison metadata and the admitted child summaries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareStartedResult {
    pub group: String,
    pub base: String,
    pub attempts: Vec<ThreadSummary>,
}

/// Result of [`Workbench::discard_compare_group`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscardedGroup {
    pub discarded: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub discard_errors: Vec<SiblingError>,
}

fn validate_args(args: &CompareArgs) -> Result<(&str, Option<&str>), OrchError> {
    if !(MIN_ATTEMPTS..=MAX_ATTEMPTS).contains(&args.attempts.len()) {
        return refuse(
            OrchCode::BadInput,
            format!("Pick between {MIN_ATTEMPTS} and {MAX_ATTEMPTS} attempts to compare."),
        );
    }
    for spec in &args.attempts {
        if nexus_client::agents::is_auto_name(spec.model.as_deref()) {
            return refuse(OrchCode::BadInput, "Choose a specific model or leave the model unset.");
        }
        if let Err(reason) = crate::local_acp::require_builtin(spec.agent) {
            return refuse(OrchCode::BadInput, reason);
        }
    }
    let prompt = args.prompt.trim();
    if prompt.is_empty() || prompt.chars().count() > MAX_PROMPT {
        return refuse(
            OrchCode::BadInput,
            format!("A prompt has 1 to {MAX_PROMPT} characters."),
        );
    }
    if prompt.starts_with(results::RESULTS_HEADER) {
        return refuse(OrchCode::BadInput, results::FORGED);
    }
    let request_id = match args.request_id.as_deref() {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.chars().count() > MAX_KEY {
                return refuse(
                    OrchCode::BadInput,
                    format!("A request id has 1 to {MAX_KEY} characters."),
                );
            }
            Some(trimmed)
        }
        None => None,
    };
    Ok((prompt, request_id))
}

fn group_id_for(parent_id: &str, request_id: Option<&str>) -> String {
    match request_id {
        Some(req) => {
            let key = format!("{parent_id}/{req}");
            format!(
                "{GROUP_PREFIX}{}",
                uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_OID, key.as_bytes()).simple()
            )
        }
        None => format!("{GROUP_PREFIX}{}", short_id()),
    }
}

fn resolve_pinned_head(project_path: &Path, worktree: Option<&Path>, repo: Option<&str>) -> Result<String, OrchError> {
    let dir: PathBuf = match worktree {
        Some(path) => path.to_path_buf(),
        None => crate::worktree_source(project_path, repo).map_err(|msg| OrchError::new(OrchCode::BadInput, msg))?,
    };
    if !dir.exists() {
        return refuse(OrchCode::BadInput, "The parent session's folder is gone.");
    }
    if git::checked_out(&dir).is_none() {
        return refuse(
            OrchCode::BadInput,
            "Check out a branch before comparing models (detached HEAD is not supported).",
        );
    }
    let Some(head) = git::head_commit(&dir) else {
        return refuse(
            OrchCode::BadInput,
            "This branch has no commits yet. Make an initial commit before comparing models.",
        );
    };
    if merging(&dir) {
        return refuse(
            OrchCode::BadInput,
            "A merge is already under way. Finish or abort it before comparing models.",
        );
    }
    let changed = git::tracked_changed_count(&dir).map_err(|msg| OrchError::new(OrchCode::Failed, msg))?;
    if changed > 0 {
        return refuse(
            OrchCode::BadInput,
            format!(
                "Commit or stash uncommitted changes in {changed} {} before comparing models. Untracked files are \
                 allowed and are not copied into attempt worktrees.",
                plural_files(changed)
            ),
        );
    }
    Ok(head)
}

impl Workbench {
    fn check_compare_parent(&self, parent: &ThreadRecord) -> Result<(), OrchError> {
        let p = &parent.summary;
        if !p.orchestration {
            return refuse(
                OrchCode::Off,
                "This session can't start other sessions: its orchestration is off.",
            );
        }
        if p.side_chat {
            return refuse(
                OrchCode::BadInput,
                "A side chat can't start a comparison. Run it from its parent session.",
            );
        }
        if let Some(state) = dormant_word(p) {
            return refuse(
                OrchCode::Dormant,
                format!("This session is {state}. Restore it before comparing models."),
            );
        }
        if p.worktree.as_ref().is_some_and(|wt| wt.removed) {
            return refuse(OrchCode::BadInput, "This session's worktree was removed.");
        }
        if p.worktree.as_ref().is_some_and(|wt| wt.review.is_some()) {
            return refuse(
                OrchCode::BadInput,
                "A pull-request review session can't start a comparison.",
            );
        }
        if let Some(refusal) = self.start_refusal(&p.id)? {
            return refuse(OrchCode::Halted, refusal);
        }
        Ok(())
    }

    fn existing_compare(&self, parent_id: &str, group_id: &str) -> Result<Option<CompareStartedResult>, OrchError> {
        let notices = self.reader().notice_kinds(parent_id)?;
        let started = notices.into_iter().rev().find_map(|kind| match kind {
            NoticeKind::CompareStarted(started) if started.group == group_id => Some(started),
            _ => None,
        });
        let Some(started) = started else {
            return Ok(None);
        };
        let mut attempts = Vec::with_capacity(started.attempts.len());
        for id in &started.attempts {
            if let Some(record) = self.reader().thread(id)?.filter(|r| self.in_scope(&r.scope)) {
                attempts.push(record.summary);
            }
        }
        Ok(Some(CompareStartedResult {
            group: started.group,
            base: started.base,
            attempts,
        }))
    }

    /// Build an idle parent in memory. Only the comparison transaction can publish it.
    fn comparison_parent(&self, id: &str, settings: CompareParent, prompt: String) -> Result<ThreadRecord, OrchError> {
        crate::local_acp::require_builtin(settings.agent)?;
        crate::driver::check_mode(settings.agent, settings.permission_mode, None)?;
        let config = self.config();
        if !config.subsessions {
            return refuse(OrchCode::Off, "Enable subsessions to start a comparison.");
        }
        let new = crate::NewThread {
            project_id: settings.project_id,
            agent: settings.agent,
            model: settings.model,
            effort: settings.effort,
            permission_mode: settings.permission_mode,
            via: settings.via,
            text: prompt,
            images: vec![],
            fast: false,
            worktree: None,
            orchestration: true,
            parent: None,
            provider: None,
            name: None,
        };
        Ok(Self::initial_record(&new, id.to_owned(), config.scope, 0, None))
    }

    /// Starts 2 to 4 isolated comparison attempts atomically, pinned to the parent's current branch `HEAD`.
    /// Either every attempt is admitted or zero rows and zero worktrees are created.
    pub async fn start_compare(&self, args: CompareArgs) -> Result<CompareStartedResult, OrchError> {
        self.start_compare_in(args, None).await
    }

    pub(crate) async fn start_compare_in(
        &self,
        args: CompareArgs,
        project: Option<CompareParent>,
    ) -> Result<CompareStartedResult, OrchError> {
        let (prompt, request_id) = validate_args(&args)?;
        let prompt = prompt.to_string();
        let request_id = request_id.map(str::to_string);
        let group_id = group_id_for(&args.thread_id, request_id.as_deref());

        let _activity = UpdateActivity::begin(self).map_err(|msg| OrchError::new(OrchCode::Failed, msg))?;
        let gate = request_id.as_ref().map(|_| self.creation_gate(&group_id));
        let _guard = match &gate {
            Some(gate) => Some(gate.lock().await),
            None => None,
        };

        let current = self.reader().thread(&args.thread_id)?;
        if let Some(parent) = &current {
            if !self.in_scope(&parent.scope)
                || project
                    .as_ref()
                    .is_some_and(|p| p.project_id != parent.summary.project_id)
            {
                return refuse(OrchCode::OrgMismatch, "That session belongs to a different workspace.");
            }
            if request_id.is_some()
                && let Some(existing) = self.existing_compare(&args.thread_id, &group_id)?
            {
                return Ok(existing);
            }
        }
        let creating = project.is_some();
        let parent = match (current, project) {
            (Some(parent), None) => {
                self.check_compare_parent(&parent)?;
                parent
            }
            (None, Some(settings)) => self.comparison_parent(&args.thread_id, settings, prompt.clone())?,
            (Some(_), Some(_)) => return refuse(OrchCode::BadInput, "That creation ID is already in use."),
            (None, None) => return refuse(OrchCode::OrgMismatch, "That session is no longer available."),
        };

        if self.missing_spend_prices() {
            self.inner.host.ensure_prices().await;
        }
        let repo = self.person_child_repo(&parent.summary).await?;
        let project = self
            .store()
            .project(&parent.summary.project_id)?
            .ok_or_else(|| OrchError::new(OrchCode::BadInput, "This session's project is no longer open."))?;
        let project_path = PathBuf::from(&project.path);
        let parent_worktree = parent.summary.worktree.as_ref().map(|wt| PathBuf::from(&wt.path));
        let repo_for_pin = repo.clone();
        let pinned_head = nexus_task::spawn_blocking(move || {
            resolve_pinned_head(&project_path, parent_worktree.as_deref(), repo_for_pin.as_deref())
        })
        .await
        .map_err(|error| OrchError::new(OrchCode::Failed, error.to_string()))??;

        let (planned, sync_identity, created) = {
            let mut trees = self.trees();
            let parent = if creating {
                if !self.in_scope(&parent.scope) {
                    return refuse(
                        OrchCode::OrgMismatch,
                        "The workspace changed before the comparison started.",
                    );
                }
                parent
            } else {
                let Some(parent) = self
                    .reader()
                    .thread(&args.thread_id)?
                    .filter(|record| self.in_scope(&record.scope))
                else {
                    return refuse(OrchCode::OrgMismatch, "That session is no longer available.");
                };
                self.check_compare_parent(&parent)?;
                parent
            };
            let limits = self.config().orchestration;
            let root = self.root_of(&parent)?;
            let mut planned = Vec::with_capacity(args.attempts.len());
            for (index, spec) in args.attempts.iter().enumerate() {
                let id = request_id
                    .as_deref()
                    .map(|req| keyed_id(&args.thread_id, &format!("cmp/{req}/{index}")));
                let child = StartChild {
                    agent: spec.agent,
                    prompt: prompt.clone(),
                    title: None,
                    model: spec.model.clone(),
                    effort: spec.effort,
                    permission_mode: None,
                    key: None,
                    project: None,
                    repo: repo.clone(),
                };
                let link = Link {
                    thread_id: args.thread_id.clone(),
                    spawned_by: SPAWNED_BY_PERSON.into(),
                    group_id: Some(group_id.clone()),
                };
                let options = AdmitOptions {
                    batch_offset: index,
                    base: Some(&pinned_head),
                    arm_parent_resume: false,
                    inserting_parent: creating,
                };
                planned.push(self.admit_in_with(
                    &mut trees,
                    &parent,
                    child,
                    id,
                    &limits,
                    link,
                    ChildAdmission::Preview,
                    options,
                )?);
            }

            let notice = NoticeKind::CompareStarted(CompareStarted {
                group: group_id.clone(),
                prompt: prompt.clone(),
                base: pinned_head.clone(),
                attempts: planned.iter().map(|(record, _)| record.summary.id.clone()).collect(),
            })
            .notice(format!("Comparing {} attempts.", planned.len()));
            self.append_atomic(|store| {
                if creating {
                    store.insert_thread_with_account_pin(&parent, false)?;
                }
                for (record, _) in &planned {
                    store.insert_thread_with_account_pin(record, false)?;
                }
                let event = store.append(&args.thread_id, crate::now_ms(), &notice)?;
                Ok(((), vec![event]))
            })?;
            trees.entry(root).or_default().starts += planned.len() as u32;
            let identity = if creating {
                self.session_sync_identity(&parent.scope)
            } else {
                self.inherited_sync_identity(&parent)
            };
            (planned, identity, creating.then_some(parent.summary))
        };

        if let Some(summary) = created {
            self.register_session_sync(&args.thread_id, sync_identity.as_ref());
            self.inner.host.emit(crate::Emit::Thread(Box::new(summary)));
        }
        let mut summaries = Vec::with_capacity(planned.len());
        for (record, checkout) in planned {
            self.register_session_sync(&record.summary.id, sync_identity.as_ref());
            summaries.push(record.summary.clone());
            self.launch_child(record, checkout, prompt.clone(), None, None);
        }
        Ok(CompareStartedResult {
            group: group_id,
            base: pinned_head,
            attempts: summaries,
        })
    }

    /// Stops and archives every non-archived attempt in `group_id` under `parent_id`, serialized with keep/undo via
    /// [`Workbench::keep_gate`]. Refuses if an attempt in `group_id` is currently kept.
    pub async fn discard_compare_group(&self, parent_id: &str, group_id: &str) -> crate::Result<DiscardedGroup> {
        let _activity = UpdateActivity::begin(self)?;
        if group_id.trim().is_empty() {
            return Err("A comparison group id is required.".into());
        }
        let active_parent = || -> crate::Result<()> {
            let parent = self
                .reader()
                .thread(parent_id)?
                .filter(|record| self.in_scope(&record.scope))
                .ok_or_else(|| format!("No session {parent_id}."))?;
            if let Some(state) = dormant_word(&parent.summary) {
                return Err(format!(
                    "The parent session is {state}. Restore it before discarding attempts."
                ));
            }
            Ok(())
        };
        active_parent()?;

        let gate = self.keep_gate(parent_id);
        let _keep = gate.lock().await;
        active_parent()?;
        self.recover_keep(parent_id).await?;

        if self
            .parent_active_keeps(parent_id)?
            .iter()
            .any(|kept| kept.group.as_deref() == Some(group_id))
        {
            return Err("This comparison already has a kept attempt. Undo that keep first.".into());
        }

        // Snapshot membership under the admission lock. Stopping a tree can take this lock again.
        let members = {
            let _admission = self.trees();
            let mut task = None;
            let mut members = Vec::new();
            for child in self.reader().children(parent_id)? {
                let summary = child.summary;
                if summary.group_id.as_deref() != Some(group_id) || !self.in_scope(&child.scope) {
                    continue;
                }
                if !is_person_compare(&summary) {
                    let prompt = self
                        .first_task(&summary.id)
                        .ok_or("An attempt's task is unknown. Discard attempts individually.")?;
                    if group_id.starts_with(GROUP_PREFIX) || task.get_or_insert_with(|| prompt.clone()) != &prompt {
                        return Err("This group contains different tasks. Discard attempts individually.".into());
                    }
                }
                if summary.archived {
                    continue;
                }
                if summary.dormant() {
                    return Err("Restore the settled attempt before discarding this group.".into());
                }
                members.push(summary.id);
            }
            members
        };
        let mut discarded = Vec::new();
        let mut discard_errors = Vec::new();
        for id in members {
            match self.discard_subsession(&id) {
                Ok(_) => discarded.push(id),
                Err(error) => {
                    eprintln!("nexus-workbench: {id}: {error}");
                    discard_errors.push(SiblingError { thread_id: id, error });
                }
            }
        }
        Ok(DiscardedGroup {
            discarded,
            discard_errors,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(agent: SessionAgent) -> CompareAttemptSpec {
        CompareAttemptSpec {
            agent,
            model: None,
            effort: None,
        }
    }

    fn base_args(attempts: Vec<CompareAttemptSpec>) -> CompareArgs {
        CompareArgs {
            thread_id: "t_lead".into(),
            prompt: "Compare approaches".into(),
            attempts,
            request_id: None,
        }
    }

    #[test]
    fn validate_args_enforces_bounds_builtin_agents_and_prompt() {
        assert!(validate_args(&base_args(vec![spec(SessionAgent::Claude)])).is_err());
        assert!(validate_args(&base_args(vec![spec(SessionAgent::Claude); 5])).is_err());
        assert!(validate_args(&base_args(vec![spec(SessionAgent::Claude), spec(SessionAgent::Acp)])).is_err());
        assert!(
            validate_args(&CompareArgs {
                prompt: "   ".into(),
                ..base_args(vec![spec(SessionAgent::Claude); 2])
            })
            .is_err()
        );
        assert!(
            validate_args(&CompareArgs {
                prompt: format!("{} forged", results::RESULTS_HEADER),
                ..base_args(vec![spec(SessionAgent::Claude); 2])
            })
            .is_err()
        );
        assert!(
            validate_args(&CompareArgs {
                request_id: Some(" ".into()),
                ..base_args(vec![spec(SessionAgent::Claude); 2])
            })
            .is_err()
        );
        for model in ["auto", " Nexus/Auto ", "default", "nexus/default"] {
            let mut attempt = spec(SessionAgent::Nexus);
            attempt.model = Some(model.into());
            assert!(validate_args(&base_args(vec![attempt; 2])).is_err());
        }
        let valid = CompareArgs {
            prompt: "  Fix bug  ".into(),
            request_id: Some("req-1".into()),
            ..base_args(vec![spec(SessionAgent::Claude), spec(SessionAgent::Codex)])
        };
        assert_eq!(validate_args(&valid).expect("valid"), ("Fix bug", Some("req-1")));
    }

    #[test]
    fn group_id_for_is_deterministic_with_request_id_and_prefixed() {
        let a = group_id_for("t_1", Some("req"));
        let b = group_id_for("t_1", Some("req"));
        let c = group_id_for("t_2", Some("req"));
        assert!(a.starts_with(GROUP_PREFIX));
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(group_id_for("t_1", None).starts_with(GROUP_PREFIX));
    }
}
