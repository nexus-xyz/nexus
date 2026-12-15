use std::collections::HashMap;
use std::panic::AssertUnwindSafe;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use chrono::{DateTime, Utc};
use futures::FutureExt;
use tokio::sync::Mutex as AsyncMutex;
use tokio::time::Instant;

use super::PlanLogin;
use super::report::{ReportOptions, Stops, UsageReport, report};
use super::stops::Stop;
use crate::event::{SessionAgent, ThreadSummary, Via};
use crate::plan_book::{PlanBook, PlanReport, ResetBoundary};
use crate::plans::PlanUsage;
use crate::{Emit, Result, Workbench};

const REPORT_COOLDOWN: Duration = Duration::from_secs(60);
const REPORT_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy)]
enum RefreshFailure {
    Timeout,
    Panic,
}

impl RefreshFailure {
    fn note(self) -> &'static str {
        match self {
            Self::Timeout => "The usage read timed out. This report uses the last known readings.",
            Self::Panic => "The usage read failed. This report uses the last known readings.",
        }
    }
}

#[derive(Default)]
pub(crate) struct Usage {
    state: Mutex<State>,
    refresh: AsyncMutex<()>,
}

#[derive(Default)]
struct State {
    book: PlanBook,
    plans: Vec<PlanUsage>,
    last_host_read: Option<Instant>,
    refresh_failure: Option<RefreshFailure>,
    received: HashMap<PlanLogin, std::time::Instant>,
    stops: Stops,
}

impl Usage {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn accept(&self, plans: &[PlanUsage], started: std::time::Instant) {
        let mut state = self.state();
        state.last_host_read = Some(Instant::now());
        if plans.is_empty() {
            return;
        }
        let mut plans = plans.to_vec();
        let mut fresh = Vec::with_capacity(plans.len());
        let received = std::time::Instant::now();
        let mut batch_received = HashMap::with_capacity(plans.len());
        for plan in &mut plans {
            let login = (plan.agent, plan.account.clone());
            let mut receipt = received;
            if let Some(reset) = state.book.reset_boundary(login.0, &login.1)
                && reset.follows(plan.fetched_at, started)
            {
                // Keep the login in the batch and leave rotation's raw result intact.
                if let Some(previous) = state
                    .plans
                    .iter()
                    .find(|previous| previous.agent == plan.agent && previous.account == plan.account)
                {
                    *plan = previous.clone();
                    receipt = state.received[&login];
                } else {
                    clear_limits(plan);
                }
            } else {
                fresh.push(plan.clone());
            }
            batch_received.insert(login, receipt);
        }
        state.book.read(&fresh);
        state.plans = plans;
        state.received = batch_received;
        state.refresh_failure = None;
        let State { book, plans, stops, .. } = &mut *state;
        stops.forget_older_evidence(book);
        stops.clear_fetched(book, plans);
    }

    fn forget(&self, agent: SessionAgent, account: Option<String>, boundary: ResetBoundary) {
        let mut state = self.state();
        let login = (agent, account);
        if state
            .book
            .reset_boundary(login.0, &login.1)
            .is_some_and(|before| before.started >= boundary.started)
        {
            return;
        }
        state.book.forget_before(agent, &login.1, boundary);
        let State { stops, book, .. } = &mut *state;
        stops.forget_older_evidence(book);
        if let Some(received) = state.received.get(&login).copied() {
            for plan in &mut state.plans {
                if plan.agent == agent && plan.account == login.1 && boundary.follows(plan.fetched_at, received) {
                    clear_limits(plan);
                }
            }
        }
    }
}

fn clear_limits(plan: &mut PlanUsage) {
    plan.limits.clear();
    plan.resets = None;
    plan.fetched_at = None;
}

impl Workbench {
    /// Read usage for the proposed subsession, using the caller's route when it is known.
    pub async fn usage_report(
        &self,
        agent: Option<SessionAgent>,
        model: Option<&str>,
        via: Option<Via>,
    ) -> Result<UsageReport> {
        self.refresh_usage().await;
        let now = Utc::now();
        let config = self.config();
        let mut stops = self.plan_stops(&config.scope, now)?;
        let active: Vec<_> = SessionAgent::ALL
            .into_iter()
            .filter(|agent| crate::harness::harness(*agent).accounts().is_some())
            .filter_map(|agent| {
                let rotation = self.rotation_of(agent)?;
                Some((agent, rotation.choose_for(&rotation.active, false, model)))
            })
            .collect();
        let state = self.inner.usage.state();
        stops.forget_older_evidence(&state.book);
        stops.prefer_recorded(&state.stops);
        let mut readings = state.book.readings(&state.plans);
        for reading in &mut readings {
            if let Some((_, account)) = active.iter().find(|(agent, _)| *agent == reading.plan.agent) {
                reading.active = *account == reading.plan.account;
            }
        }
        let mut report = report(
            &readings,
            now,
            ReportOptions {
                agent,
                model,
                via,
                subsessions: config.subsession_agents,
                inventory: None,
                stops: &stops,
            },
        );
        if let Some(failure) = state.refresh_failure {
            for row in &mut report.agents {
                row.note = Some(match row.note.take() {
                    Some(note) => format!("{} {note}", failure.note()),
                    None => failure.note().into(),
                });
            }
        }
        Ok(report)
    }

    fn plan_stops(&self, scope: &str, now: DateTime<Utc>) -> Result<Stops> {
        let mut stops = Stops::new();
        for thread in self.reader().threads(scope)? {
            let summary = thread.summary;
            if summary.via != Via::Subscription || summary.provider.is_some() {
                continue;
            }
            let Some(saved) = crate::limit_stop::shown(summary.limited, summary.status) else {
                continue;
            };
            let Some(resets_at) = saved.resets_at.and_then(DateTime::from_timestamp_millis) else {
                continue;
            };
            let login = (summary.agent, summary.account);
            let ended = self.reader().last_turn_ends(&summary.id)?;
            let at = ended.first().map(|turn| turn.at);
            let stop = Stop {
                at: at.and_then(DateTime::from_timestamp_millis),
                resets_at: Some(resets_at),
                model: specific_model(summary.model),
                window_label: None,
                thread: Some(summary.id),
                cleared: false,
            };
            if stop.live(now) {
                stops.record(login, stop, now);
            }
        }
        Ok(stops)
    }

    pub(crate) fn record_plan_refusal(
        &self,
        summary: &ThreadSummary,
        model: Option<String>,
        at: i64,
        resets_at: Option<i64>,
    ) {
        let mut state = self.inner.usage.state();
        let agent = summary.agent;
        let login = (agent, summary.account.clone());
        let Some(time) = DateTime::from_timestamp_millis(at) else {
            return;
        };
        if state
            .book
            .refusal_cutoff(login.0, &login.1)
            .is_none_or(|cutoff| at > cutoff)
        {
            let mut stop = Stop {
                at: Some(time),
                resets_at: resets_at.and_then(DateTime::from_timestamp_millis),
                model: specific_model(model),
                window_label: None,
                thread: Some(summary.id.clone()),
                cleared: false,
            };
            let readings = state.book.readings(&state.plans);
            if let Some(reading) = readings
                .iter()
                .find(|reading| reading.plan.agent == agent && reading.plan.account == login.1)
            {
                stop.bind(agent, &reading.limits);
            }
            state.stops.record(login, stop, time);
        }
    }

    /// Forget a login after its banked reset cleared the current usage window.
    pub fn forget_plan_usage(&self, agent: SessionAgent, account: Option<String>) {
        self.forget_plan_usage_before(agent, account, ResetBoundary::capture());
    }

    /// Forget evidence older than the start of a successful reset request.
    pub fn forget_plan_usage_before(&self, agent: SessionAgent, account: Option<String>, boundary: ResetBoundary) {
        self.inner.usage.forget(agent, account, boundary);
    }

    pub(crate) fn report_plan(&self, report: PlanReport) {
        {
            let mut state = self.inner.usage.state();
            let State { book, plans, stops, .. } = &mut *state;
            book.reported(&report);
            stops.clear_fetched(book, plans);
        }
        self.inner.host.emit(Emit::Plan(report));
    }

    /// Rotation still receives each host read at its existing call sites.
    pub(crate) async fn read_plans_for_rotation(&self) -> Vec<PlanUsage> {
        self.read_plans().await
    }

    async fn read_plans(&self) -> Vec<PlanUsage> {
        let started = std::time::Instant::now();
        let plans = self.inner.host.plans().await;
        self.inner.usage.accept(&plans, started);
        plans
    }

    async fn refresh_usage(&self) {
        // Keep a started read alive if its caller stops waiting. Later callers wait on the same gate.
        let workbench = self.clone();
        let read = tokio::spawn(async move {
            let usage = &workbench.inner.usage;
            let _refresh = usage.refresh.lock().await;
            if usage
                .state()
                .last_host_read
                .is_some_and(|at| at.elapsed() < REPORT_COOLDOWN)
            {
                return;
            }
            let read = AssertUnwindSafe(workbench.read_plans()).catch_unwind();
            let failure = match tokio::time::timeout(REPORT_TIMEOUT, read).await {
                Ok(Ok(_)) => return,
                Ok(Err(_)) => RefreshFailure::Panic,
                Err(_) => RefreshFailure::Timeout,
            };
            let mut state = usage.state();
            state.last_host_read = Some(Instant::now());
            state.refresh_failure = Some(failure);
        });
        let _ = read.await;
    }
}

fn specific_model(model: Option<String>) -> Option<String> {
    model.filter(|model| !nexus_client::agents::is_auto_name(Some(model)))
}

#[cfg(test)]
#[path = "workbench_tests.rs"]
mod tests;
