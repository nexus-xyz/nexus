//! The core protocol's `schedules` operations. The handlers of the older `wb_schedule_*` calls do the work.
#![expect(
    clippy::result_large_err,
    reason = "a refusal is the protocol's own error, built once for a call"
)]

use std::collections::HashMap;

use nexus_protocol::error::ErrorObject;
use nexus_protocol::schedules as wire;
use nexus_protocol::wire::{Time, Token};
use tokio::sync::watch;

use super::{
    MOVED, NEWER, Overlap, Run, RunStatus, Schedule, ScheduleInput, ScheduleView, Trigger, Unfit, WebhookSecret, When,
};
use crate::Workbench;
use crate::api::Api;
use crate::start_resolver::{Asked, NotStarted, Runner, request_id, route_id};

type Found<T> = std::result::Result<T, ErrorObject>;

/// Why a schedule that moved to a local bot does not change or run here: it would run twice.
const RUNS_AS_BOT: &str = "It runs as a local bot now. Change it on the bot's page.";

fn failed(why: impl Into<String>) -> ErrorObject {
    ErrorObject::new("server_error", why)
}

fn refused(why: impl Into<String>) -> ErrorObject {
    ErrorObject::new("invalid_request", why)
}

fn no_schedule(why: impl Into<String>) -> ErrorObject {
    refused(why).with_param("schedule")
}

impl From<Unfit> for ErrorObject {
    fn from(unfit: Unfit) -> ErrorObject {
        match unfit {
            Unfit::Refused {
                field: Some(field),
                why,
            } => refused(why).with_param(field),
            Unfit::Refused { field: None, why } => refused(why),
            Unfit::Failed(why) => failed(why),
        }
    }
}

fn time(at: i64) -> Time {
    let at = chrono::DateTime::from_timestamp_millis(at).unwrap_or_default();
    Time(at.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true))
}

fn times(when: When) -> wire::ScheduleTimes {
    match when {
        When::Interval { minutes } => wire::ScheduleTimes::Interval { minutes },
        When::Weekly { days, minute } => wire::ScheduleTimes::Weekly { days, minute },
        When::Manual => wire::ScheduleTimes::Manual,
    }
}

fn when(times: wire::ScheduleTimes) -> When {
    match times {
        wire::ScheduleTimes::Interval { minutes } => When::Interval { minutes },
        wire::ScheduleTimes::Weekly { days, minute } => When::Weekly { days, minute },
        wire::ScheduleTimes::Manual => When::Manual,
    }
}

fn overlap(asked: &wire::ScheduleOverlap) -> std::result::Result<Overlap, Unfit> {
    Overlap::parse(asked.as_str()).ok_or_else(|| Unfit::argument("overlap", "An overlap is skip, queue or allow."))
}

fn run(run: Run) -> wire::ScheduleRun {
    wire::ScheduleRun {
        at: time(run.at),
        trigger: match run.trigger {
            Trigger::Time => wire::ScheduleTrigger::Time,
            Trigger::Webhook => wire::ScheduleTrigger::Webhook,
            Trigger::Now => wire::ScheduleTrigger::Now,
        },
        status: match run.status {
            RunStatus::Started => wire::ScheduleRunStatus::Started,
            RunStatus::Failed => wire::ScheduleRunStatus::Failed,
            RunStatus::Skipped => wire::ScheduleRunStatus::Skipped,
        },
        session: run.thread_id,
        note: run.note,
    }
}

/// A schedule as an app sees it, with the name of its project.
fn seen(view: ScheduleView, project_name: Option<String>) -> wire::Schedule {
    let ScheduleView { schedule, webhook_url } = view;
    wire::Schedule {
        waits_for_person: schedule.waits_for_person(),
        project_name,
        agent: schedule.agent.as_str().into(),
        effort: schedule.effort.map(|effort| effort.as_str().into()),
        mode: schedule.permission_mode.as_str().into(),
        provider: route_id(schedule.via, schedule.agent).as_str().into(),
        when: (!schedule.newer).then(|| times(schedule.when)),
        overlap: match schedule.overlap {
            Overlap::Skip => wire::ScheduleOverlap::Skip,
            Overlap::Queue => wire::ScheduleOverlap::Queue,
            Overlap::Allow => wire::ScheduleOverlap::Allow,
        },
        next_run_at: schedule.next_run_at.map(time),
        runs: schedule.runs.into_iter().map(run).collect(),
        webhook: schedule.webhook.then_some(wire::ScheduleWebhook { url: webhook_url }),
        created_at: time(schedule.created_at),
        moved_to_bot: schedule.moved.map(|moved| moved.bot_id),
        id: schedule.id,
        project: schedule.project_id,
        title: schedule.title,
        model: schedule.model,
        worktree: schedule.worktree,
        repo: schedule.repo,
        enabled: schedule.enabled,
        runs_per_day: schedule.max_runs_per_day,
        catch_up: schedule.catch_up,
        timeout_minutes: schedule.timeout_minutes,
        created_by: schedule.created_by,
        newer: schedule.newer,
    }
}

/// `input` with who runs it.
fn run_by(input: ScheduleInput, runner: Runner) -> ScheduleInput {
    ScheduleInput {
        agent: runner.agent,
        model: runner.model,
        effort: runner.effort,
        permission_mode: runner.mode,
        via: runner.via,
        ..input
    }
}

/// `schedule` with the changes of `args`. `runner` is who runs it now, when that changed.
fn changed(
    schedule: &Schedule,
    args: wire::UpdateScheduleArgs,
    runner: Option<Runner>,
) -> std::result::Result<ScheduleInput, Unfit> {
    if schedule.moved.is_some() {
        return Err(Unfit::argument("schedule", RUNS_AS_BOT));
    }
    let timeout = args.timeout_minutes.or(schedule.timeout_minutes);
    let input = ScheduleInput {
        project_id: args.project.unwrap_or_else(|| schedule.project_id.clone()),
        title: Some(args.title.unwrap_or_else(|| schedule.title.clone())),
        prompt: args.prompt.unwrap_or_else(|| schedule.prompt.clone()),
        agent: schedule.agent,
        model: schedule.model.clone(),
        permission_mode: schedule.permission_mode,
        effort: schedule.effort,
        via: schedule.via,
        worktree: args.worktree.unwrap_or(schedule.worktree),
        repo: args.repo.or_else(|| schedule.repo.clone()),
        when: args.when.map_or_else(|| schedule.when.clone(), when),
        enabled: args.enabled.unwrap_or(schedule.enabled),
        max_runs_per_day: Some(args.runs_per_day.unwrap_or(schedule.max_runs_per_day)),
        catch_up: args.catch_up.unwrap_or(schedule.catch_up),
        overlap: args.overlap.as_ref().map_or(Ok(schedule.overlap), overlap)?,
        timeout_minutes: timeout.filter(|minutes| *minutes != 0),
    };
    Ok(match runner {
        Some(runner) => run_by(input, runner),
        None => input,
    })
}

/// Who runs `schedule` after the change `args`. None: the change leaves that as it is.
fn asked(schedule: &Schedule, args: &wire::UpdateScheduleArgs) -> Option<Asked> {
    let fields = [
        &args.project,
        &args.agent,
        &args.model,
        &args.effort,
        &args.mode,
        &args.provider,
    ];
    if fields.into_iter().all(Option::is_none) {
        return None;
    }
    let agent = schedule.agent.as_str();
    // The model, the effort and the plan belong to the agent.
    let same = args.agent.as_deref().is_none_or(|asked| asked == agent);
    let kept = |value: Option<String>| value.filter(|_| same);
    let effort = schedule.effort.map(|effort| effort.as_str().to_owned());
    let provider = route_id(schedule.via, schedule.agent).as_str().to_owned();
    Some(Asked {
        agent: args.agent.clone().or_else(|| Some(agent.to_owned())),
        model: args.model.clone().or_else(|| kept(schedule.model.clone())),
        effort: args.effort.clone().or_else(|| kept(effort)),
        mode: args
            .mode
            .clone()
            .or_else(|| Some(schedule.permission_mode.as_str().to_owned())),
        provider: args.provider.clone().or_else(|| kept(Some(provider))),
    })
}

/// Whether `args` only turns the schedule off.
fn only_off(args: &wire::UpdateScheduleArgs) -> bool {
    *args
        == wire::UpdateScheduleArgs {
            schedule: args.schedule.clone(),
            enabled: Some(false),
            idempotency_key: args.idempotency_key.clone(),
            ..wire::UpdateScheduleArgs::default()
        }
}

/// Moves when [`seen_schedules`] can answer something else.
pub fn schedule_news(workbench: &Workbench) -> watch::Receiver<()> {
    workbench.store().schedule_news()
}

/// `listSchedules`: the oldest first.
pub fn seen_schedules(workbench: &Workbench) -> Found<Vec<wire::Schedule>> {
    let projects = workbench.store().projects().map_err(failed)?.into_iter();
    let names: HashMap<String, String> = projects.map(|project| (project.id, project.name)).collect();
    let views = workbench.schedules().map_err(failed)?.into_iter();
    Ok(views
        .map(|view| {
            let name = names.get(&view.schedule.project_id).cloned();
            seen(view, name)
        })
        .collect())
}

fn seen_schedule(workbench: &Workbench, view: ScheduleView) -> Found<wire::Schedule> {
    let project = workbench.store().project(&view.schedule.project_id).map_err(failed)?;
    Ok(seen(view, project.map(|project| project.name)))
}

fn known_schedule(workbench: &Workbench, id: &str) -> Found<ScheduleView> {
    // Before the read: a name that arrives between the two only makes the answer careful.
    let person_unknown = workbench.person_unknown();
    workbench.schedule_view_of(id).map_err(|why| match person_unknown {
        true => ErrorObject::new(
            "engine_signed_out",
            "This Nexus host does not know now whose schedules it shows, so it cannot tell whether it has this one.",
        )
        .with_param("schedule"),
        false => no_schedule(why),
    })
}

/// A schedule that this computer may run: not one of a newer Nexus, and not one that runs as a bot.
fn own_schedule(workbench: &Workbench, id: &str) -> Found<Schedule> {
    let ScheduleView { schedule, .. } = known_schedule(workbench, id)?;
    if schedule.newer {
        return Err(no_schedule(NEWER));
    }
    if schedule.moved.is_some() {
        return Err(no_schedule(RUNS_AS_BOT));
    }
    Ok(schedule)
}

impl Api {
    async fn off_thread<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Workbench) -> Found<T> + Send + 'static,
    ) -> Found<T> {
        let workbench = self.workbench().clone();
        nexus_task::spawn_blocking(move || work(&workbench))
            .await
            .map_err(|error| failed(error.to_string()))?
    }

    /// `getSchedule`.
    pub async fn get_schedule(&self, id: String) -> Found<wire::GetScheduleAnswer> {
        self.off_thread(move |workbench| {
            let view = known_schedule(workbench, &id)?;
            Ok(wire::GetScheduleAnswer {
                prompt: view.schedule.prompt.clone(),
                schedule: seen_schedule(workbench, view)?,
            })
        })
        .await
    }

    /// `addSchedule`.
    pub async fn add_schedule(&self, args: wire::AddScheduleArgs) -> std::result::Result<wire::Schedule, NotStarted> {
        let asked = Asked {
            agent: args.agent,
            model: args.model,
            effort: args.effort,
            mode: args.mode,
            provider: args.provider,
        };
        let runner = self.scheduled_runner(&args.project, asked).await?;
        let input = ScheduleInput {
            project_id: args.project,
            title: args.title,
            prompt: args.prompt,
            agent: runner.agent,
            model: runner.model,
            permission_mode: runner.mode,
            effort: runner.effort,
            via: runner.via,
            worktree: args.worktree.unwrap_or(true),
            repo: args.repo,
            when: when(args.when),
            enabled: args.enabled.unwrap_or(true),
            max_runs_per_day: args.runs_per_day,
            catch_up: args.catch_up.unwrap_or(true),
            overlap: args
                .overlap
                .as_ref()
                .map_or(Ok(Overlap::Skip), overlap)
                .map_err(ErrorObject::from)?,
            timeout_minutes: args.timeout_minutes.filter(|minutes| *minutes != 0),
        };
        let added = self.off_thread(move |workbench| {
            let view = workbench.save_schedule_as(None, |_| Ok(input), None)?;
            seen_schedule(workbench, view)
        });
        Ok(added.await?)
    }

    /// `updateSchedule`.
    pub async fn update_schedule(
        &self,
        args: wire::UpdateScheduleArgs,
    ) -> std::result::Result<wire::Schedule, NotStarted> {
        if only_off(&args) {
            let off = self.off_thread(move |workbench| {
                known_schedule(workbench, &args.schedule)?;
                workbench.pause_schedule(&args.schedule).map_err(failed)?;
                seen_schedule(workbench, known_schedule(workbench, &args.schedule)?)
            });
            return Ok(off.await?);
        }
        let id = args.schedule.clone();
        let before = self.off_thread(move |workbench| own_schedule(workbench, &id)).await?;
        let runner = match asked(&before, &args) {
            Some(asked) => {
                let project = args.project.as_ref().unwrap_or(&before.project_id);
                Some(self.scheduled_runner(project, asked).await?)
            }
            None => None,
        };
        let saved = self.off_thread(move |workbench| {
            let id = args.schedule.clone();
            let change = |now: Option<&Schedule>| changed(now.ok_or_else(Unfit::gone)?, args, runner);
            let view = workbench.save_schedule_as(Some(&id), change, None)?;
            seen_schedule(workbench, view)
        });
        Ok(saved.await?)
    }

    /// `deleteSchedule`.
    pub async fn remove_schedule(&self, id: String) -> Found<()> {
        self.off_thread(move |workbench| {
            if known_schedule(workbench, &id)?.schedule.moved.is_some() {
                return Err(no_schedule(MOVED));
            }
            workbench.delete_schedule(&id).map_err(failed)
        })
        .await
    }

    /// `runSchedule`: the id of the session it started. A retry with the same `key` finds that session.
    pub async fn start_schedule(&self, id: String, key: &str) -> Found<String> {
        let schedule = self.off_thread(move |workbench| own_schedule(workbench, &id)).await?;
        let request = request_id(&self.workbench().config().scope, key);
        let started = self.workbench().run_schedule_once(&schedule.id, request).await;
        Ok(started.map_err(refused)?.id)
    }

    /// `setScheduleWebhook`.
    pub async fn change_schedule_webhook(&self, id: String, on: bool) -> Found<Option<wire::NewScheduleWebhook>> {
        let schedule = self.off_thread(move |workbench| own_schedule(workbench, &id)).await?;
        let secret = self.workbench().set_schedule_webhook(&schedule.id, on).await;
        Ok(secret
            .map_err(refused)?
            .map(|WebhookSecret { url, token }| wire::NewScheduleWebhook {
                url,
                token: Token::from(token),
            }))
    }
}
