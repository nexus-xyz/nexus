use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read};
use std::path::Path;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use super::report::{public_label, public_tier};
use super::{PlanLogin, REPORT_COOLDOWN};
use crate::event::SessionAgent;
use crate::plans::{Limit, NoReading, PlanSource, PlanUsage, Resets};

const MAX_BYTES: u64 = 256 * 1024;
const CACHE_FILE: &str = "round-v1.json";

/// The unfiltered results of one attempt. The lock protects the reservation and result together.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Round {
    started_at: Stamp,
    checked_at: Option<Stamp>,
    pub timed_out: bool,
    pub plans: Vec<Reading>,
}

impl Round {
    pub fn reserved() -> Self {
        Self {
            started_at: Stamp::now(),
            checked_at: None,
            timed_out: false,
            plans: vec![],
        }
    }

    pub fn completed(&mut self, timed_out: bool) {
        self.checked_at = Some(Stamp::now());
        self.timed_out = timed_out;
    }

    pub fn finished(&self) -> bool {
        self.checked_at.is_some()
    }

    pub fn checked_at(&self) -> Option<DateTime<Utc>> {
        self.checked_at.unwrap_or(self.started_at).time()
    }

    fn fresh(&self, now: DateTime<Utc>) -> bool {
        let anchor = self.checked_at.unwrap_or(self.started_at);
        anchor.0 >= self.started_at.0
            && anchor
                .time()
                .is_some_and(|at| (now - at).to_std().is_ok_and(|age| age < REPORT_COOLDOWN))
    }
}

/// Milliseconds since the Unix epoch.
#[derive(Clone, Copy, Deserialize, Serialize)]
struct Stamp(i64);

impl Stamp {
    fn now() -> Self {
        Self(Utc::now().timestamp_millis())
    }

    fn time(self) -> Option<DateTime<Utc>> {
        DateTime::from_timestamp_millis(self.0)
    }
}

pub(super) fn read(dir: &Path) -> Option<Round> {
    let path = dir.join(CACHE_FILE);
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    let round: Round = serde_json::from_slice(&bytes).ok()?;
    round.fresh(Utc::now()).then_some(round)
}

pub(super) fn write(dir: &Path, round: &Round) -> io::Result<()> {
    let bytes = serde_json::to_vec(round)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    crate::private_fs::write(&dir.join(CACHE_FILE), &bytes)
}

pub(super) async fn lock(dir: &Path, deadline: Instant) -> io::Result<File> {
    crate::private_fs::create_dir_all(dir)?;
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    crate::private_fs::restrict_dir(dir)?;

    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let file = open_regular(&dir.join("round.lock"), &mut options)?;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                tokio::time::sleep_until((Instant::now() + Duration::from_millis(50)).min(deadline)).await;
            }
            Err(TryLockError::WouldBlock) => return Err(io::ErrorKind::TimedOut.into()),
            Err(TryLockError::Error(error)) => return Err(error),
        }
    }
}

fn open_regular(path: &Path, options: &mut OpenOptions) -> io::Result<File> {
    match fs::symlink_metadata(path) {
        Ok(meta) if !meta.is_file() => return Err(io::ErrorKind::InvalidData.into()),
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    #[cfg(unix)]
    {
        use nix::fcntl::OFlag;
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags((OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK).bits());
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(file)
}

/// Only fields needed to build a report. Never copy an identity, raw tier name or diagnostic.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Reading {
    agent: SessionAgent,
    account: Option<String>,
    profile_key: [u8; 32],
    plan: Option<String>,
    signed_in: bool,
    limits: Vec<Limit>,
    resets: Option<Resets>,
    no_reading: Option<NoReading>,
    google_cloud: bool,
    unavailable: bool,
    source: PlanSource,
    fetched_at: Option<i64>,
}

impl Reading {
    pub fn new(plan: PlanUsage, login: &PlanLogin, profile_key: [u8; 32]) -> Self {
        let public_plan = public_tier(&plan).map(str::to_owned);
        Self {
            agent: login.0,
            account: login.1.clone(),
            profile_key,
            plan: public_plan,
            signed_in: plan.signed_in,
            limits: plan.limits.into_iter().filter_map(public_limit).collect(),
            resets: plan.resets,
            no_reading: plan
                .no_reading
                .or_else(|| plan.error.is_some().then_some(NoReading::Failed)),
            google_cloud: plan.google_cloud,
            unavailable: plan.unavailable,
            source: plan.source,
            fetched_at: plan.fetched_at,
        }
    }

    pub fn login(&self) -> PlanLogin {
        (self.agent, self.account.clone())
    }

    pub fn for_profile(self, profile_key: &[u8; 32]) -> Option<PlanUsage> {
        (profile_key == &self.profile_key).then(|| self.into_plan())
    }

    fn into_plan(self) -> PlanUsage {
        PlanUsage {
            agent: self.agent,
            account: self.account,
            plan: self.plan,
            signed_in: self.signed_in,
            limits: self.limits,
            resets: self.resets,
            no_reading: self.no_reading,
            google_cloud: self.google_cloud,
            unavailable: self.unavailable,
            source: self.source,
            fetched_at: self.fetched_at,
            ..PlanUsage::signed_out(self.agent, None)
        }
    }
}

fn public_limit(mut limit: Limit) -> Option<Limit> {
    // Do not turn a private model name into a quota that applies to the whole plan.
    let scoped = !limit.models.is_empty();
    limit.models.retain(|model| public_label(model).is_some());
    if scoped && limit.models.is_empty() {
        return None;
    }
    if public_label(&limit.label).is_none() {
        // An unrecognized model-specific Claude window must stay scoped.
        if !scoped && limit.label.starts_with("Weekly · ") {
            return None;
        }
        limit.label = "Limit".into();
    }
    limit.used_percent.is_finite().then_some(limit)
}

#[cfg(test)]
#[path = "cache_tests.rs"]
mod tests;
