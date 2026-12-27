//! The scheduled sessions of the fake's computer. No run starts by itself: `runSchedule` starts one, and a scenario's
//! setup gives the ones that ran, or that an agent added.

use nexus_protocol::args::Empty;
use nexus_protocol::conformance::SetupSchedule as Kept;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::schedules::{
    AddScheduleArgs, GetScheduleArgs, Schedule, ScheduleCommandArgs, ScheduleOverlap, ScheduleRun, ScheduleRunStatus,
    ScheduleTimes, ScheduleTrigger, ScheduleWebhook, SchedulesChanged, SetScheduleWebhookArgs, UpdateScheduleArgs,
};
use nexus_protocol::wire::Time;
use serde_json::{Value, json};

use crate::calls::{Answer, Effect, parse};
use crate::engine::Session;
use crate::workspace::Workspace;
use crate::{FakeServer, Follows, Watch, clock};

const AGENTS: &[&str] = &["claude", "codex", "nexus"];
const MODES: &[&str] = &["default", "auto", "acceptEdits", "plan", "bypassPermissions"];
/// A schedule's runs in one day, when the caller gives no number.
const RUNS_PER_DAY: u32 = 12;
const MINUTE_MS: u64 = 60_000;
const DAY_MINUTES: u64 = 24 * 60;
/// When the fake's clock starts: Monday, 07:00.
const START_DAY: u64 = 1;
const START_MINUTE: u64 = 7 * 60;

fn refused(param: &str, message: &str) -> ErrorObject {
    ErrorObject::new("invalid_request", message).with_param(param)
}

fn start_refused(param: &str) -> ErrorObject {
    ErrorObject::new("start_refused", format!("This {param} is not available.")).with_param(param)
}

/// A field where a blank text or `default` stands for none.
fn own(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.trim().is_empty() && value != "default")
}

fn check(schedule: &mut Schedule, prompt: &str) -> Result<(), ErrorObject> {
    if !AGENTS.contains(&schedule.agent.as_str()) {
        return Err(start_refused("agent"));
    }
    if !MODES.contains(&schedule.mode.as_str()) {
        return Err(start_refused("mode"));
    }
    if schedule.provider != "nexus" && !schedule.provider.starts_with("subscription:") {
        return Err(start_refused("provider"));
    }
    if prompt.is_empty() {
        return Err(refused("prompt", "Give the schedule a prompt."));
    }
    if schedule.title.trim().is_empty() {
        schedule.title = prompt.lines().next().unwrap_or_default().to_owned();
    }
    if !(1..=48).contains(&schedule.runs_per_day) {
        return Err(refused("runsPerDay", "A schedule runs 1 to 48 times a day."));
    }
    schedule.timeout_minutes = schedule.timeout_minutes.filter(|minutes| *minutes != 0);
    if schedule.timeout_minutes.is_some_and(|minutes| minutes > 1440) {
        return Err(refused("timeoutMinutes", "A run's time limit is 1 to 1440 minutes."));
    }
    if let ScheduleOverlap::Other(_) = schedule.overlap {
        return Err(refused("overlap", "An overlap is skip, queue or allow."));
    }
    match &mut schedule.when {
        Some(ScheduleTimes::Interval { minutes }) if !(10..=10_080).contains(minutes) => {
            Err(refused("when", "An interval is 10 minutes to one week."))
        }
        Some(ScheduleTimes::Weekly { days, minute }) => {
            days.sort_unstable();
            days.dedup();
            if days.is_empty() || days.iter().any(|day| *day > 6) || *minute >= 1440 {
                return Err(refused("when", "Choose at least one day, and a time of it."));
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// The first time after `now`, on the fake's clock. Its computer is in UTC.
fn next(when: Option<&ScheduleTimes>, now: u64) -> Option<u64> {
    match when? {
        ScheduleTimes::Interval { minutes } => Some(now + u64::from(*minutes) * MINUTE_MS),
        ScheduleTimes::Weekly { days, minute } => {
            let since_midnight = START_MINUTE * MINUTE_MS + now;
            let today = since_midnight / (DAY_MINUTES * MINUTE_MS);
            let time = (today..=today + 7).find_map(|day| {
                let at = (day * DAY_MINUTES + u64::from(*minute)) * MINUTE_MS;
                let weekday = (START_DAY + day) % 7;
                (at > since_midnight && days.iter().any(|picked| u64::from(*picked) == weekday)).then_some(at)
            });
            time.map(|at| at - START_MINUTE * MINUTE_MS)
        }
        ScheduleTimes::Manual => None,
    }
}

impl FakeServer {
    fn project_name(&self, id: &str) -> Option<String> {
        let project = self.projects.iter().find(|project| project.id == id);
        project.map(|project| project.name.clone())
    }

    fn seen_schedules(&self) -> Vec<Schedule> {
        let seen = self.schedules.iter().map(|kept| Schedule {
            project_name: self.project_name(&kept.schedule.project),
            ..kept.schedule.clone()
        });
        seen.collect()
    }

    fn schedule_at(&self, id: &str) -> Result<usize, ErrorObject> {
        let at = self.schedules.iter().position(|kept| kept.schedule.id == id);
        at.ok_or_else(|| refused("schedule", "That schedule no longer exists."))
    }

    /// A schedule that this computer may run.
    fn own_schedule_at(&self, id: &str) -> Result<usize, ErrorObject> {
        let at = self.schedule_at(id)?;
        let schedule = &self.schedules[at].schedule;
        if schedule.newer || schedule.moved_to_bot.is_some() {
            return Err(refused("schedule", "This Nexus can only turn it off or delete it."));
        }
        Ok(at)
    }

    /// Keeps `kept` at `at`, or as a new one, with its next time.
    fn keep_schedule(&mut self, mut kept: Kept, at: Option<usize>, timed: bool) -> Answer {
        let schedule = &mut kept.schedule;
        if timed {
            let next = next(schedule.when.as_ref(), self.clock).filter(|_| schedule.enabled);
            schedule.next_run_at = next.map(|at| Time(clock::time(at)));
        }
        schedule.waits_for_person = schedule.created_by.is_some() && !schedule.enabled;
        let at = at.unwrap_or(self.schedules.len());
        match self.schedules.get_mut(at) {
            Some(known) => *known = kept,
            None => self.schedules.push(kept),
        }
        Ok(json!({"schedule": self.seen_schedules()[at]}))
    }

    pub(crate) fn list_schedules(&self, args: &Value) -> Answer {
        let Empty {} = parse(args)?;
        Ok(json!({"schedules": self.seen_schedules()}))
    }

    pub(crate) fn get_schedule(&self, args: &Value) -> Answer {
        let args: GetScheduleArgs = parse(args)?;
        let at = self.schedule_at(&args.schedule)?;
        Ok(json!({"schedule": self.seen_schedules()[at], "prompt": self.schedules[at].prompt}))
    }

    pub(crate) fn add_schedule(&mut self, args: &Value) -> Answer {
        let args: AddScheduleArgs = parse(args)?;
        if self.project_name(&args.project).is_none() {
            return Err(start_refused("project"));
        }
        let mut schedule = Schedule {
            id: format!("sc_{}", self.schedule_counter),
            project: args.project,
            project_name: None,
            title: args.title.unwrap_or_default().trim().to_owned(),
            agent: args.agent.unwrap_or_else(|| "claude".into()),
            model: own(args.model),
            effort: own(args.effort),
            mode: args.mode.unwrap_or_else(|| "default".into()),
            provider: args.provider.unwrap_or_else(|| "nexus".into()),
            worktree: args.worktree.unwrap_or(true),
            repo: own(args.repo),
            when: Some(args.when),
            enabled: args.enabled.unwrap_or(true),
            runs_per_day: args.runs_per_day.unwrap_or(RUNS_PER_DAY),
            catch_up: args.catch_up.unwrap_or(true),
            overlap: args.overlap.unwrap_or(ScheduleOverlap::Skip),
            timeout_minutes: args.timeout_minutes,
            next_run_at: None,
            runs: Vec::new(),
            webhook: None,
            created_at: Time(self.now()),
            created_by: None,
            waits_for_person: false,
            newer: false,
            moved_to_bot: None,
        };
        let prompt = args.prompt.trim().to_owned();
        check(&mut schedule, &prompt)?;
        self.schedule_counter += 1;
        self.keep_schedule(Kept { schedule, prompt }, None, true)
    }

    pub(crate) fn update_schedule(&mut self, args: &Value) -> Answer {
        let only_off = args["enabled"] == false
            && args.as_object().is_some_and(|args| {
                args.keys()
                    .all(|key| ["schedule", "enabled", "idempotencyKey"].contains(&key.as_str()))
            });
        let args: UpdateScheduleArgs = parse(args)?;
        if only_off {
            let at = self.schedule_at(&args.schedule)?;
            let mut kept = self.schedules[at].clone();
            kept.schedule.enabled = false;
            return self.keep_schedule(kept, Some(at), true);
        }
        let at = self.own_schedule_at(&args.schedule)?;
        let Kept { mut schedule, prompt } = self.schedules[at].clone();
        if args
            .project
            .as_deref()
            .is_some_and(|project| self.project_name(project).is_none())
        {
            return Err(start_refused("project"));
        }
        schedule.project = args.project.unwrap_or(schedule.project);
        if self.project_name(&schedule.project).is_none() {
            return Err(refused("project", "That project is no longer open."));
        }
        if let Some(agent) = args.agent.filter(|agent| *agent != schedule.agent) {
            (schedule.model, schedule.effort) = (None, None);
            schedule.provider = "nexus".into();
            schedule.agent = agent;
        }
        let timed = args.enabled.is_some_and(|enabled| enabled != schedule.enabled)
            || args
                .when
                .as_ref()
                .is_some_and(|when| Some(when) != schedule.when.as_ref());
        schedule.model = args.model.map_or(schedule.model, |model| own(Some(model)));
        schedule.effort = args.effort.map_or(schedule.effort, |effort| own(Some(effort)));
        schedule.repo = args.repo.map_or(schedule.repo, |repo| own(Some(repo)));
        schedule.mode = args.mode.unwrap_or(schedule.mode);
        schedule.provider = args.provider.unwrap_or(schedule.provider);
        schedule.title = args.title.map_or(schedule.title, |title| title.trim().to_owned());
        schedule.when = args.when.or(schedule.when);
        schedule.enabled = args.enabled.unwrap_or(schedule.enabled);
        schedule.worktree = args.worktree.unwrap_or(schedule.worktree);
        schedule.runs_per_day = args.runs_per_day.unwrap_or(schedule.runs_per_day);
        schedule.catch_up = args.catch_up.unwrap_or(schedule.catch_up);
        schedule.overlap = args.overlap.unwrap_or(schedule.overlap);
        schedule.timeout_minutes = args.timeout_minutes.or(schedule.timeout_minutes);
        let prompt = args.prompt.map_or(prompt, |prompt| prompt.trim().to_owned());
        check(&mut schedule, &prompt)?;
        self.keep_schedule(Kept { schedule, prompt }, Some(at), timed)
    }

    pub(crate) fn delete_schedule(&mut self, args: &Value) -> Answer {
        let args: ScheduleCommandArgs = parse(args)?;
        let at = self.schedule_at(&args.schedule)?;
        if self.schedules[at].schedule.moved_to_bot.is_some() {
            return Err(refused("schedule", "It runs as a local bot now."));
        }
        self.schedules.remove(at);
        Ok(json!({}))
    }

    pub(crate) fn run_schedule(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let args: ScheduleCommandArgs = parse(args)?;
        let at = self.own_schedule_at(&args.schedule)?;
        let id = format!("cs_{}", self.session_counter);
        let turn = format!("tu_{}", self.turn_counter);
        self.session_counter += 1;
        self.turn_counter += 1;
        let now = self.now();
        let Kept { schedule, prompt } = &mut self.schedules[at];
        schedule.runs.insert(
            0,
            ScheduleRun {
                at: Time(now.clone()),
                trigger: ScheduleTrigger::Now,
                status: ScheduleRunStatus::Started,
                session: Some(id.clone()),
                note: None,
            },
        );
        let row = json!({
            "id": id, "kind": "code", "title": schedule.title, "state": "running", "where": {"kind": "local"},
            "org": null, "project": schedule.project, "agent": schedule.agent, "model": schedule.model,
            "parent": null, "archived": false, "createdAt": now, "updatedAt": now,
        });
        let user = json!({"kind": "user", "text": prompt});
        let workspace = Workspace::new(&Default::default(), &now);
        let mut session = Session::new(row.as_object().cloned().unwrap_or_default(), workspace);
        session
            .turns
            .insert(turn.clone(), json!({"id": turn, "state": "queued"}));
        let row = session.row();
        self.sessions.insert(id.clone(), session);
        after.push(Effect::Store {
            session: id.clone(),
            event: user,
            turn: None,
        });
        after.push(Effect::Store {
            session: id,
            event: json!({"kind": "turnStart", "turnId": turn}),
            turn: Some(turn),
        });
        Ok(json!({ "row": row }))
    }

    pub(crate) fn set_webhook(&mut self, args: &Value) -> Answer {
        let args: SetScheduleWebhookArgs = parse(args)?;
        let at = self.own_schedule_at(&args.schedule)?;
        if !args.on {
            self.schedules[at].schedule.webhook = None;
            return Ok(json!({}));
        }
        self.schedule_counter += 1;
        let token = format!("token-{}", self.schedule_counter);
        let url = format!("http://127.0.0.1:47617/v1/schedules/{}/run", args.schedule);
        self.schedules[at].schedule.webhook = Some(ScheduleWebhook { url: Some(url.clone()) });
        Ok(json!({"webhook": {"url": url, "token": token}}))
    }

    /// The first push of a watch on the schedules: all of them.
    pub(crate) fn start_schedules(&mut self, sub: u32) {
        let schedules = self.seen_schedules();
        let watch = Watch {
            session: String::new(),
            follows: Follows::Schedules(schedules.clone()),
            read: 0,
        };
        self.watches.insert(sub, watch);
        let all = SchedulesChanged {
            reset: true,
            schedules,
            removed: Vec::new(),
            person_unknown: false,
        };
        self.send_to(sub, "schedulesChanged", json!(all), None);
    }

    /// Sends each watch on the schedules what changed since its last push.
    pub(crate) fn send_schedules(&mut self) {
        let now = self.seen_schedules();
        let subs: Vec<u32> = self.watches.keys().copied().collect();
        for sub in subs {
            let Some(Follows::Schedules(told)) = self.watches.get_mut(&sub).map(|watch| &mut watch.follows) else {
                continue;
            };
            let told = std::mem::replace(told, now.clone());
            let gone = told.iter().filter(|old| !now.iter().any(|new| new.id == old.id));
            let change = SchedulesChanged {
                reset: false,
                schedules: now.iter().filter(|new| !told.contains(new)).cloned().collect(),
                removed: gone.map(|old| old.id.clone()).collect(),
                person_unknown: false,
            };
            if change != SchedulesChanged::default() {
                self.send_to(sub, "schedulesChanged", json!(change), None);
            }
        }
    }
}
