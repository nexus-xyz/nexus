//! The workbench reads cron lines in IANA zones through the app (`Host::crons`), with `nexus-cron`, the bot editor's
//! reader. The workbench itself carries no time zone database, so the CLI that links it does not either.

use chrono::{DateTime, FixedOffset, Utc};
use nexus_cron::{Cron, zone};
use nexus_workbench::schedules::local_triggers::{CronAt, Crons};

/// `nexus-cron`, for the workbench.
pub struct NexusCrons;

impl Crons for NexusCrons {
    fn check(&self, cron: &CronAt) -> Result<CronAt, String> {
        let line = Cron::parse(&cron.line).map_err(|error| format!("cron: {}", error.line))?;
        let zone = zone(&cron.timezone).map_err(|error| format!("timezone: {error}"))?;
        Ok(CronAt {
            line: line.line().to_string(),
            timezone: zone.name().to_string(),
        })
    }

    fn next_runs(&self, cron: &CronAt, after: DateTime<Utc>, count: usize) -> Vec<DateTime<FixedOffset>> {
        match (Cron::parse(&cron.line), zone(&cron.timezone)) {
            (Ok(line), Ok(zone)) => line.next_runs_in(&zone, after, count),
            _ => Vec::new(),
        }
    }
}
