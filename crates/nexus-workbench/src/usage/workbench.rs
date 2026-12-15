use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use chrono::{DateTime, Utc};
use tokio::sync::Mutex as AsyncMutex;
use tokio::time::Instant;

use super::PlanLogin;
use super::report::{ReportOptions, Stops, UsageReport, report};
use crate::event::{SessionAgent, Via};
use crate::plan_book::{PlanBook, PlanReport};
use crate::plans::PlanUsage;
use crate::{Emit, Result, Workbench};

const REPORT_COOLDOWN: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(crate) struct Usage {
    state: Mutex<State>,
    refresh: AsyncMutex<()>,
}

#[derive(Default)]
struct State {
    book: PlanBook,
    plans: Vec<PlanUsage>,
    serial: u64,
    last_applied: u64,
    last_host_read: Option<Instant>,
    reset_at: HashMap<PlanLogin, i64>,
}

impl Usage {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn accept(&self, serial: u64, plans: &[PlanUsage]) {
        let mut state = self.state();
        if serial <= state.last_applied {
            return;
        }
        state.last_applied = serial;
        state.book.read(plans);
        state.plans = plans.to_vec();
        state.last_host_read = Some(Instant::now());
    }

    fn start_read(&self) -> u64 {
        let mut state = self.state();
        state.serial += 1;
        state.serial
    }

    fn forget(&self, agent: SessionAgent, account: Option<String>) {
        let mut state = self.state();
        // Discard answers from probes that began before the reset. Those reads still count toward the cooldown.
        state.last_applied = state.serial;
        state.reset_at.insert((agent, account.clone()), crate::now_ms());
        state.book.forget(agent, account.clone());
        for plan in &mut state.plans {
            if plan.agent == agent && plan.account == account {
                plan.limits.clear();
                plan.resets = None;
                plan.fetched_at = None;
            }
        }
    }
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
        let resets = self.inner.usage.state().reset_at.clone();
        let stops = self.plan_stops(&config.scope, now, &resets)?;
        let active: Vec<_> = SessionAgent::ALL
            .into_iter()
            .filter(|agent| crate::harness::harness(*agent).accounts().is_some())
            .map(|agent| (agent, self.active_account_of(agent)))
            .collect();
        let state = self.inner.usage.state();
        let mut readings = state.book.readings(&state.plans);
        for reading in &mut readings {
            if let Some((_, account)) = active.iter().find(|(agent, _)| *agent == reading.plan.agent) {
                reading.active = *account == reading.plan.account;
            }
        }
        Ok(report(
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
        ))
    }

    fn plan_stops(&self, scope: &str, now: DateTime<Utc>, resets: &HashMap<PlanLogin, i64>) -> Result<Stops> {
        let mut stops = Stops::new();
        for thread in self.reader().threads(scope)? {
            let summary = thread.summary;
            if summary.via != Via::Subscription || summary.provider.is_some() {
                continue;
            }
            let Some(at) = crate::limit_stop::shown(summary.limited, summary.status)
                .and_then(|stop| stop.resets_at)
                .and_then(DateTime::from_timestamp_millis)
                .filter(|at| *at > now)
            else {
                continue;
            };
            let login = (summary.agent, summary.account);
            // A banked reset clears a prior stop for this report. A new refused turn can stop the login again.
            if let Some(reset) = resets.get(&login)
                && self
                    .reader()
                    .last_turn_ends(&summary.id)?
                    .first()
                    .is_none_or(|turn| turn.at <= *reset)
            {
                continue;
            }
            stops
                .entry(login)
                .and_modify(|stop| *stop = (*stop).max(at))
                .or_insert(at);
        }
        Ok(stops)
    }

    /// Forget a login after its banked reset cleared the current usage window.
    pub fn forget_plan_usage(&self, agent: SessionAgent, account: Option<String>) {
        self.inner.usage.forget(agent, account);
    }

    pub(crate) fn report_plan(&self, report: PlanReport) {
        self.inner.usage.state().book.reported(&report);
        self.inner.host.emit(Emit::Plan(report));
    }

    /// Rotation still receives each host read at its existing call sites.
    pub(crate) async fn read_plans_for_rotation(&self) -> Vec<PlanUsage> {
        self.read_plans().await
    }

    async fn read_plans(&self) -> Vec<PlanUsage> {
        let serial = self.inner.usage.start_read();
        let plans = self.inner.host.plans().await;
        self.inner.usage.accept(serial, &plans);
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
            workbench.read_plans().await;
            // A reset can invalidate the result while a probe is in flight. It still counts toward the cooldown.
            usage.state().last_host_read = Some(Instant::now());
        });
        if let Err(error) = read.await {
            eprintln!("nexus-workbench: plan usage read stopped: {error}");
        }
    }
}

#[cfg(test)]
#[path = "workbench_tests.rs"]
mod tests;
