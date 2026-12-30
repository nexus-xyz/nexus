//! Schedules an agent keeps through the app's tools (`schedule_session`, `list_schedules`, `cancel_schedule` in
//! [`crate::orchestra::tools`]). An agent schedules on its own session's project, with its own route (the person's own
//! sign-in for agents without a Gateway route; Gateway for the built-in agent), and never above its own permission
//! mode or effort. It lists the project's schedules, and cancels only those an agent added: the
//! person's own stay theirs. The person sees and edits all of them in Settings. An agent asks the person to turn one
//! on with `request_schedule_enable` ([`super::approval`]).
//!
//! A cron line in an explicit IANA zone runs as a local bot's trigger, not as a Workbench schedule
//! ([`Workbench::schedule_cron_for`]). The schedule tools name it `<bot id>/<trigger id>`
//! ([`super::local_triggers::reference`]), and the same rules hold: it starts off, only the person turns it on, and
//! it stays listed in Settings › Schedules.

use serde_json::json;

use super::local_triggers::{self, CronAt};
use super::{Overlap, Schedule, ScheduleInput, ScheduleView, When, to_bots};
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
    /// The calling session, in the signed-in organization.
    pub(super) fn schedule_caller(&self, caller: &str) -> Result<crate::store::ThreadRecord, OrchError> {
        self.reader()
            .thread(caller)?
            .filter(|record| self.in_scope(&record.scope))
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
    pub async fn schedule_for(&self, caller: &str, request: AgentSchedule) -> Result<ScheduleView, OrchError> {
        let input = self.agent_schedule_input(caller, request).await?;
        self.save_schedule(None, input, Some(caller.to_string()))
            .map_err(|message| OrchError::new(OrchCode::BadInput, message))
    }

    /// What the caller's agent may schedule, checked as [`Self::schedule_for`] says, turned off.
    async fn agent_schedule_input(&self, caller: &str, mut request: AgentSchedule) -> Result<ScheduleInput, OrchError> {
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
        Ok(ScheduleInput {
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
        })
    }

    /// Adds a cron schedule on the caller's project, as the caller's agent asked: `cron` in its own IANA zone. It runs
    /// as a local bot's `time` trigger ([`super::local_triggers`]), so it needs local bots on and Nexus signed in;
    /// elsewhere it is refused. The bot and its trigger are made off: only the person turns the trigger on, with
    /// Turn on on the card [`Self::request_schedule_enable`] shows. The rest is checked as [`Self::schedule_for`]
    /// checks it (`request.when` is not used).
    pub async fn schedule_cron_for(
        &self,
        caller: &str,
        request: AgentSchedule,
        cron: CronAt,
    ) -> Result<serde_json::Value, OrchError> {
        let off = || {
            OrchError::new(
                OrchCode::BadInput,
                "A cron schedule runs as a local bot, and local bots are off here or Nexus is signed out. Use \
                 every_minutes, or weekly_days with time.",
            )
        };
        // A bot's trigger has no time limit: one the agent asks for would not hold.
        if request.timeout_minutes.is_some() {
            return Err(OrchError::new(
                OrchCode::BadInput,
                "A cron schedule runs as a local bot's trigger, which has no time limit. Leave out timeout_minutes.",
            ));
        }
        let crons = self.inner.host.crons().ok_or_else(off)?;
        let cron = crons
            .check(&cron)
            .map_err(|message| OrchError::new(OrchCode::BadInput, message))?;
        let gateway = self.local_bots_gateway().await.ok_or_else(off)?;
        let mut input = self.agent_schedule_input(caller, request).await?;
        let project = self
            .store()
            .project(&input.project_id)?
            .ok_or_else(|| OrchError::new(OrchCode::BadInput, "That project is no longer open."))?;
        // The trigger's `filter.workbench.repo`, checked as a Workbench schedule's is ([`super::checked_repo`]).
        input.repo = super::checked_repo(std::path::Path::new(&project.path), input.repo.take())
            .map_err(|message| OrchError::new(OrchCode::BadInput, message))?;
        let now = self.config().schedule_clock.now();
        let schedule = Schedule::build(input, String::new(), None, Some(caller.to_string()), now, &chrono::Utc)
            .map_err(|message| OrchError::new(OrchCode::BadInput, message))?;
        let body = to_bots::bot_body(&schedule)
            .ok_or_else(|| OrchError::new(OrchCode::BadInput, crate::local_acp::LOCAL_ONLY))?;
        let refused =
            |what: &str, error: String| OrchError::new(OrchCode::Failed, format!("Gateway refused {what}: {error}"));
        let bot = gateway
            .post(nexus_client::bots::BOTS, body)
            .await
            .map_err(|error| refused("the bot", error.to_string()))?;
        let bot_id = bot["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or_else(|| refused("the bot", "it answered no id".into()))?
            .to_string();
        let trigger = gateway
            .post(
                &nexus_client::bot_triggers::triggers(&bot_id),
                to_bots::cron_trigger_body(&schedule, &cron),
            )
            .await;
        let trigger_id = match trigger.as_ref().map(|answer| answer["id"].as_str().unwrap_or_default()) {
            Ok(id) if !id.is_empty() => id.to_string(),
            failed => {
                // No bot without its trigger: one nobody asked for would stay listed, empty.
                let why = failed.map_or_else(|error| error.to_string(), |_| "it answered no id".into());
                if let Err(error) = gateway.delete(&nexus_client::bots::one(&bot_id)).await {
                    eprintln!("nexus-workbench: an agent's cron schedule: its bot {bot_id} stays: {error}");
                }
                return Err(refused("the trigger", why));
            }
        };
        let next_runs: Vec<String> = chrono::DateTime::from_timestamp_millis(now)
            .map(|now| crons.next_runs(&cron, now, 3))
            .unwrap_or_default()
            .iter()
            .map(|run| run.to_rfc3339())
            .collect();
        Ok(json!({
            "id": local_triggers::reference(&bot_id, &trigger_id),
            "botId": bot_id,
            "triggerId": trigger_id,
            "title": schedule.title,
            "cron": cron.line,
            "timezone": cron.timezone,
            "enabled": false,
            "nextRuns": next_runs,
            "next": format!(
                "It is off. To turn it on, call {} with this id: the person sees it on a card and clicks Turn on.",
                crate::orchestra::tools::REQUEST_ENABLE
            ),
        }))
    }

    /// The bots client, while local bots run here ([`crate::Config::local_bot_runs`]) and Gateway serves bots.
    pub(crate) async fn local_bots_gateway(&self) -> Option<nexus_client::Client> {
        if !self.config().local_bot_runs || !self.bots_on().await {
            return None;
        }
        self.inner.host.bots_gateway()
    }

    /// The schedules on the caller's project.
    pub fn schedules_for(&self, caller: &str) -> Result<Vec<ScheduleView>, OrchError> {
        let project = self.schedule_caller(caller)?.summary.project_id;
        Ok(self
            .schedules()?
            .into_iter()
            .filter(|view| view.schedule.project_id == project)
            .collect())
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

    /// `list_schedules`' answer with the local bots' triggers on the caller's project after the schedules
    /// ([`Self::listed_for`]), each with its id for the schedule tools, its cron line and zone, and its next 3 runs.
    /// A local bot whose triggers did not read is a row with its `error`, and so are the bots when they do not read at
    /// all: the agent knows the list is short, and still gets the project's schedules.
    /// Without local bots here, the schedules alone.
    pub async fn listed_with_triggers_for(&self, caller: &str) -> Result<serde_json::Value, OrchError> {
        let mut listed = self.listed_for(caller)?;
        let Some(gateway) = self.local_bots_gateway().await else {
            return Ok(listed);
        };
        let project = self.schedule_caller(caller)?.summary.project_id;
        // The bots not reading hides none of the project's schedules: their row says why the list is short.
        let found = match local_triggers::list_with(local_triggers::client_get(&gateway)).await {
            Ok(found) => found,
            Err(error) => {
                if let Some(rows) = listed.as_array_mut() {
                    rows.push(serde_json::json!({ "localBots": "unread", "error": error }));
                }
                return Ok(listed);
            }
        };
        let now = chrono::DateTime::from_timestamp_millis(self.config().schedule_clock.now()).unwrap_or_default();
        let crons = self.inner.host.crons();
        if let Some(rows) = listed.as_array_mut() {
            for trigger in found
                .triggers
                .iter()
                .filter(|t| t.project_id.as_deref() == Some(project.as_str()))
            {
                let mut row = serde_json::to_value(trigger).map_err(|e| OrchError::from(e.to_string()))?;
                row["addedBy"] = trigger.added_by().into();
                row["waitsForPerson"] = (trigger.created_by.is_some() && !trigger.enabled).into();
                row["nextRuns"] = trigger
                    .cron
                    .as_ref()
                    .zip(crons.as_ref())
                    .map(|(cron, crons)| {
                        crons
                            .next_runs(cron, now, 3)
                            .iter()
                            .map(|run| run.to_rfc3339())
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
                    .into();
                rows.push(row);
            }
            for failed in &found.failed {
                rows.push(serde_json::to_value(failed).map_err(|e| OrchError::from(e.to_string()))?);
            }
        }
        Ok(listed)
    }

    /// Deletes a local bot's trigger an agent added on the caller's project (`<bot id>/<trigger id>`), and its bot
    /// when that was its only trigger: the bot was made for it.
    pub async fn unschedule_trigger_for(&self, caller: &str, bot_id: &str, trigger_id: &str) -> Result<(), OrchError> {
        let project = self.schedule_caller(caller)?.summary.project_id;
        let gateway = self
            .local_bots_gateway()
            .await
            .ok_or_else(|| OrchError::new(OrchCode::BadInput, "No such schedule on this project."))?;
        let get = local_triggers::client_get(&gateway);
        let trigger = local_triggers::find_with(&get, bot_id, trigger_id)
            .await
            .ok()
            .filter(|trigger| trigger.project_id.as_deref() == Some(project.as_str()))
            .ok_or_else(|| OrchError::new(OrchCode::BadInput, "No such schedule on this project."))?;
        if trigger.created_by.is_none() {
            return Err(OrchError::new(
                OrchCode::NotYourSession,
                "The person added that schedule: only they can change it, in Settings.",
            ));
        }
        let failed = |error: nexus_client::Error| OrchError::new(OrchCode::Failed, error.to_string());
        gateway
            .delete(&nexus_client::bot_triggers::trigger(bot_id, trigger_id))
            .await
            .map_err(failed)?;
        if let Err(error) = self.store().forget_approved_trigger(&trigger.id) {
            eprintln!("nexus-workbench: {}: {error}", trigger.id);
        }
        let others = gateway
            .get(&nexus_client::bot_triggers::triggers(bot_id))
            .await
            .map(|answer| nexus_client::bot_triggers::read_triggers(&answer).len())
            .map_err(failed)?;
        if others == 0 {
            gateway.delete(&nexus_client::bots::one(bot_id)).await.map_err(failed)?;
        }
        Ok(())
    }

    /// Deletes a schedule an agent added on the caller's project.
    pub fn unschedule_for(&self, caller: &str, id: &str) -> Result<(), OrchError> {
        let caller = self.schedule_caller(caller)?;
        let schedule = self
            .schedule_in_scope(id)
            .ok()
            .filter(|schedule| schedule.project_id == caller.summary.project_id)
            .ok_or_else(|| OrchError::new(OrchCode::BadInput, "No such schedule on this project."))?;
        self.allow_nexus(&caller, schedule.agent)?;
        if schedule.created_by.is_none() {
            return Err(OrchError::new(
                OrchCode::NotYourSession,
                "The person added that schedule: only they can change it, in Settings.",
            ));
        }
        Ok(self.delete_schedule(id)?)
    }
}
