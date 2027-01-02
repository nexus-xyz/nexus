//! Schedules an agent keeps through the app's tools (`schedule_session`, `list_schedules`, `cancel_schedule` in
//! [`crate::orchestra::tools`]). An agent schedules on its own session's project, with its own route (the person's own
//! sign-in for agents without a Gateway route; Gateway for the built-in agent), and never above its own permission
//! mode or effort. It lists the project's schedules, and cancels only those an agent added: the
//! person's own stay theirs. The person sees and edits all of them in Settings. An agent asks the person to turn one
//! on with `request_schedule_enable` ([`super::approval`]).

use super::{Overlap, ScheduleInput, ScheduleView, When};
use crate::Workbench;
use crate::event::{PermissionMode, SessionAgent};
use crate::linked::{
    OrchCode, OrchError, agent_may_spend, child_via, cross_agent_refusal, effort_across, mode_refusal,
};

/// What an agent asks for. Absent fields take the calling session's.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentSchedule {
    pub prompt: String,
    pub title: Option<String>,
    pub when: When,
    pub agent: Option<SessionAgent>,
    pub model: Option<String>,
    pub permission_mode: Option<PermissionMode>,
    pub max_runs_per_day: Option<u32>,
    pub catch_up: Option<bool>,
    pub overlap: Option<Overlap>,
    pub timeout_minutes: Option<u32>,
    /// In a project that is a folder of repositories, the one each run's worktree comes from, by folder name. None:
    /// each run starts in the folder.
    pub repo: Option<String>,
}

const REVIEW_SCHEDULE: &str = "A review session can't add schedules.";

impl Workbench {
    /// The calling session, in the signed-in organization or in one the person switched away from whose runs go on:
    /// its schedules are filed in, and read from, its own organization.
    pub(super) fn schedule_caller(&self, caller: &str) -> Result<crate::store::ThreadRecord, OrchError> {
        self.reader()
            .thread(caller)?
            .filter(|record| crate::sign_ins::in_run_scope(self, &record.scope))
            .ok_or_else(|| {
                OrchError::new(
                    OrchCode::OrgMismatch,
                    "That session is not in the organization Nexus is signed in to.",
                )
            })
    }

    /// Adds a schedule on the caller's project, as the caller's agent asked. A schedule for another agent takes that
    /// agent's default model, the nearest effort it has under the caller's ([`effort_across`]), and its own sign-in
    /// when Gateway has no route for it ([`child_via`]). With "Enable cross-agent subsessions" off, another agent is
    /// refused, and one that costs credits in a session on the person's plan ([`agent_may_spend`]). An unknown or
    /// ambiguous explicit model returns `unknown_model`.
    /// [`Self::caller_trusted`] can refuse the caller with `project_not_open` or `project_untrusted`.
    /// The schedule starts off. It runs once the person turns it on: in Settings, or with Turn on on the card
    /// [`Self::request_schedule_enable`] shows.
    pub async fn schedule_for(&self, caller: &str, mut request: AgentSchedule) -> Result<ScheduleView, OrchError> {
        // A schedule keeps its title and prompt after the session.
        if crate::incognito::is(caller) {
            return Err(OrchError::new(OrchCode::BadInput, crate::incognito::NO_SCHEDULE));
        }
        let mut record = self.schedule_caller(caller)?;
        self.caller_trusted(&record)?.require_free(REVIEW_SCHEDULE)?;
        let ceiling = self.check_plan_mutation(&record, "schedule sessions")?;
        if crate::nexus_takeover::taken_over(self, &record.summary).is_some() {
            if request.agent == Some(SessionAgent::Nexus) {
                let reason = "Nexus works here on credits only until the person's plan resets. A schedule of Nexus would \
                              go on using them. Leave out the agent, or ask the person to add it in Settings.";
                return Err(OrchError::new(OrchCode::AgentNotAllowed, reason));
            }
            crate::nexus_takeover::as_on_the_plan(self, &mut record.summary);
        }
        self.allow_nexus(&record, request.agent.unwrap_or(record.summary.agent))?;
        let summary = record.summary;
        let agent = request.agent.unwrap_or(summary.agent);
        let same_agent = agent == summary.agent;
        if !same_agent && self.config().cross_agent_off {
            return Err(OrchError::new(
                OrchCode::AgentNotAllowed,
                cross_agent_refusal(summary.agent, "schedules only {agent} sessions"),
            ));
        }
        self.subsession_agent_allowed(agent)?;
        agent_may_spend(&summary, agent)?;
        let mode = request.permission_mode.unwrap_or(ceiling).lower(ceiling);
        if let Some(refusal) = mode_refusal(agent, mode, ceiling) {
            return Err(OrchError::new(OrchCode::BadInput, refusal));
        }
        if let Some(model) = self
            .resolve_linked_model(agent, request.model.as_deref(), crate::orchestra::tools::SCHEDULE)
            .await?
        {
            request.model = Some(model);
        }
        let current = self.schedule_caller(caller)?;
        self.allow_nexus(&current, agent)?;
        self.caller_trusted(&current)?.require_free(REVIEW_SCHEDULE)?;
        let ceiling = self.check_plan_mutation(&current, "schedule sessions")?;
        let mode = mode.lower(ceiling);
        if let Some(refusal) = mode_refusal(agent, mode, ceiling) {
            return Err(OrchError::new(OrchCode::BadInput, refusal));
        }
        let input = ScheduleInput {
            project_id: summary.project_id.clone(),
            title: request.title,
            prompt: request.prompt,
            agent,
            // Another agent's model is not the caller's: a Claude model would not run on Codex.
            model: request.model.or_else(|| summary.model.clone().filter(|_| same_agent)),
            permission_mode: mode,
            effort: if same_agent {
                summary.effort
            } else {
                effort_across(agent, None, summary.effort)
            },
            via: child_via(agent, crate::plan_then_key::lasting_payer(self, &summary).via),
            worktree: true,
            // In a folder of repositories: a worktree of the one the agent names ([`Self::save_schedule`] refuses
            // a name that is not one of them), or none, and each run starts in the folder. Never guessed.
            repo: request.repo,
            when: request.when,
            enabled: false,
            max_runs_per_day: request.max_runs_per_day,
            catch_up: request.catch_up.unwrap_or(true),
            overlap: request.overlap.unwrap_or_default(),
            timeout_minutes: request.timeout_minutes,
        };
        self.save_schedule(None, input, Some(caller.to_string()))
            .map_err(|message| OrchError::new(OrchCode::BadInput, message))
    }

    /// The schedules on the caller's project, in the caller's organization.
    pub fn schedules_for(&self, caller: &str) -> Result<Vec<ScheduleView>, OrchError> {
        let record = self.schedule_caller(caller)?;
        let project = record.summary.project_id;
        Ok(self
            .schedules_in(record.scope.scope())?
            .into_iter()
            .filter(|view| view.schedule.project_id == project)
            .collect())
    }

    /// Schedule `id` when it is on the caller's project, in the caller's organization.
    pub(super) fn caller_schedule(
        &self,
        caller: &crate::store::ThreadRecord,
        id: &str,
    ) -> Result<super::Schedule, OrchError> {
        self.schedule_in(caller.scope.scope(), id)
            .ok()
            .filter(|schedule| schedule.project_id == caller.summary.project_id)
            .ok_or_else(|| OrchError::new(OrchCode::BadInput, "No such schedule on this project."))
    }

    /// `list_schedules`' answer: every schedule on the caller's project, the person's too, each with who added it
    /// (`addedBy`) and whether it waits for the person to turn it on (`waitsForPerson`).
    pub fn listed_for(&self, caller: &str) -> Result<serde_json::Value, OrchError> {
        let rows = self
            .schedules_for(caller)?
            .iter()
            .map(|view| {
                let mut row = serde_json::to_value(view).map_err(|e| OrchError::from(e.to_string()))?;
                row["addedBy"] = crate::app_actions::schedules::added_by(&view.schedule).into();
                row["waitsForPerson"] = view.schedule.waits_for_person().into();
                Ok(row)
            })
            .collect::<Result<Vec<_>, OrchError>>()?;
        Ok(serde_json::Value::Array(rows))
    }

    /// Deletes a schedule an agent added on the caller's project.
    pub fn unschedule_for(&self, caller: &str, id: &str) -> Result<(), OrchError> {
        let caller = self.schedule_caller(caller)?;
        let schedule = self.caller_schedule(&caller, id)?;
        self.allow_nexus(&caller, schedule.agent)?;
        if schedule.created_by.is_none() {
            return Err(OrchError::new(
                OrchCode::NotYourSession,
                "The person added that schedule: only they can change it, in Settings.",
            ));
        }
        // One that moved to a local bot stays: its bot would run on, unlisted.
        if schedule.moved.is_some() {
            return Err(OrchError::new(OrchCode::BadInput, super::MOVED));
        }
        Ok(self.store().delete_schedule(id)?)
    }
}
