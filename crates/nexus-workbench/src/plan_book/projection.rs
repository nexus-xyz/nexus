use chrono::{DateTime, Utc};
use serde::Serialize;

use super::PlanBook;
use crate::plans::{Limit, PlanSource, PlanUsage};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitSource {
    Session,
    Probe,
    ProbeUndated,
}

/// One limit with the time and origin of the reading that supplied it.
pub struct LimitReading<'a> {
    pub limit: &'a Limit,
    pub at: Option<DateTime<Utc>>,
    pub source: LimitSource,
}

/// The current login details and the readings that supply its limits.
pub struct LoginReading<'a> {
    pub plan: &'a PlanUsage,
    pub active: bool,
    pub limits: Vec<LimitReading<'a>>,
    pub cached: bool,
}

impl PlanBook {
    /// Project each login's limits with their own freshness and origin.
    pub fn readings<'a>(&'a self, plans: &'a [PlanUsage]) -> Vec<LoginReading<'a>> {
        let mut readings: Vec<_> = plans
            .iter()
            .map(|plan| {
                let snapshot = self.snapshot(plan);
                let reading = snapshot.unwrap_or(plan);
                // The host can return the same live billing reply from the agent's probe cache.
                let session = snapshot.is_some()
                    || self
                        .snapshot_report(plan)
                        .and_then(|report| report.snapshot.as_deref())
                        .is_some_and(|last| {
                            plan.source.is_live()
                                && last.source.is_live()
                                && plan.fetched_at.is_some()
                                && plan.fetched_at == last.fetched_at
                                && plan.limits == last.limits
                        });
                let mut projected = LoginReading::direct(reading, plan.active, session);
                match self.known(plan.agent, &plan.account) {
                    Some(known)
                        if snapshot.is_none()
                            && plan.signed_in
                            && plan.error.is_none()
                            && !known.limits.is_empty()
                            && known.is(plan) =>
                    {
                        projected.limits = known
                            .limits
                            .iter()
                            .map(|dated| LimitReading::new(&dated.limit, dated.at, dated.reported))
                            .collect();
                    }
                    _ => {}
                }
                projected
            })
            .collect();
        for report in &self.snapshots {
            if plans
                .iter()
                .any(|plan| plan.agent == report.agent && plan.account == report.account)
            {
                continue;
            }
            if let Some(plan) = report.snapshot.as_deref() {
                readings.push(LoginReading::direct(plan, plan.account.is_none(), true));
            }
        }
        readings
    }
}

impl<'a> LoginReading<'a> {
    fn direct(plan: &'a PlanUsage, active: bool, session: bool) -> Self {
        let cached = matches!(plan.source, PlanSource::Cached { .. });
        let limits = plan
            .limits
            .iter()
            .map(|limit| LimitReading::new(limit, plan.fetched_at, session && !cached))
            .collect();
        Self {
            plan,
            active,
            limits,
            cached,
        }
    }
}

impl<'a> LimitReading<'a> {
    fn new(limit: &'a Limit, at: Option<i64>, session: bool) -> Self {
        let at = at.and_then(DateTime::from_timestamp_millis);
        let source = if session {
            LimitSource::Session
        } else if at.is_some() {
            LimitSource::Probe
        } else {
            LimitSource::ProbeUndated
        };
        Self { limit, at, source }
    }
}
