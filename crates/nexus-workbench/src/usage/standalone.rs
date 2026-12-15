use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use chrono::Utc;
use futures::StreamExt;
use sha2::{Digest, Sha256};
use tokio::time::Instant;

use super::cache::{self, Round};
use super::report::{Installation, Inventory, ReportOptions, Stops, UsageReport, report};
use super::{PlanLogin, PlanReads, ReadMode, prepare_with};
use crate::event::SessionAgent;
use crate::harness::{PlanProbe, harness};
use crate::linked::SubsessionAgents;
use crate::plan_book::LoginReading;

const ROUND_TIMEOUT: Duration = Duration::from_secs(30);
const OWN_ONLY: &str = "Desktop accounts are unavailable. This report includes only the agents' own logins.";
const CACHE_UNAVAILABLE: &str = "Nexus could not use the local usage cache. No new quota check ran.";
const CACHE_BUSY: &str = "Another usage check is running. Try again in a moment.";

type Profiles = HashMap<PlanLogin, [u8; 32]>;

/// Read all installed agents once per cooldown and apply the query to those readings.
/// This path has no workbench instance, account adoption, tier update, or Nexus sign-in.
pub async fn standalone_report(
    data: Option<&Path>,
    cwd: &Path,
    env: &HashMap<String, String>,
    agent: Option<SessionAgent>,
    model: Option<&str>,
) -> UsageReport {
    let lookup = |name: &str| env.get(name).cloned();
    let home = nexus_client::config::home_dir(&lookup);
    let accounts = data
        .map(|data| data.join("accounts"))
        .filter(|root| root.read_dir().is_ok());
    let cache_dir = data.map(|data| data.join("usage"));
    let programs: HashMap<_, _> = SessionAgent::ALL
        .into_iter()
        .filter_map(|agent| {
            let coding = agent.coding()?;
            let program = nexus_client::agents::find_agent(coding, env, cfg!(windows), cwd)
                .ok()
                .flatten()?;
            // Probes run from a neutral folder.
            let program = if program.is_absolute() {
                program
            } else {
                cwd.join(program)
            };
            Some((agent, program))
        })
        .collect();
    let inventory: Inventory = SessionAgent::ALL
        .into_iter()
        .map(|agent| {
            let installation = if programs.contains_key(&agent) {
                Installation::Installed
            } else {
                Installation::NotInstalled
            };
            (agent, installation)
        })
        .collect();

    let mut profiles = Profiles::new();
    let mut notes = Vec::new();
    let round = if let Some(dir) = cache_dir.as_deref() {
        let reads = prepare_with(
            SessionAgent::ALL,
            |agent| programs.get(&agent).cloned(),
            |_, _| {},
            |agent| subscription_env(agent, env),
            accounts.as_deref(),
            ReadMode::Report { browser_cache: dir },
            |agent, probe, depth| {
                let login = (agent, probe.account.clone());
                let profile = probe
                    .dir
                    .clone()
                    .or_else(|| crate::accounts::profile_dir(agent, &home, &lookup));
                let key = fingerprint(&probe, profile.as_deref());
                let read = harness(agent).read_plan(probe, depth)?;
                profiles.insert(login, key);
                Some(read)
            },
        );
        read_round(dir, reads, &profiles, &mut notes).await
    } else {
        notes.push(CACHE_UNAVAILABLE);
        Round::reserved()
    };

    if accounts.is_none() {
        notes.push(OWN_ONLY);
    }
    if round.timed_out {
        notes.push("The quota check timed out. This report includes the readings that finished.");
    }
    let now = Utc::now();
    let checked_at = round.checked_at().unwrap_or(now);
    let plans: Vec<_> = round
        .plans
        .into_iter()
        .filter_map(|reading| {
            let profile = profiles.get(&reading.login())?;
            reading.for_profile(profile)
        })
        .collect();
    // This is a single probe round. There are no session reports or previous limits to merge.
    let readings: Vec<_> = plans
        .iter()
        .map(|plan| LoginReading::direct(plan, false, false))
        .collect();
    let mut result = report(
        &readings,
        now,
        ReportOptions {
            agent,
            model,
            via: None,
            subsessions: SubsessionAgents::default(),
            inventory: Some(&inventory),
            stops: &Stops::new(),
        },
    );
    result.checked_at = checked_at;
    for note in notes {
        result.add_note(note);
    }
    result
}

fn subscription_env(agent: SessionAgent, env: &HashMap<String, String>) -> HashMap<String, String> {
    let mut env = env.clone();
    if let Some(coding) = agent.coding() {
        let entry = coding.entry();
        for name in entry.billing.plan_overrides {
            env.remove(*name);
        }
        // A launch token would replace the saved login, including for extra profiles.
        if let Some(token) = entry.sign_in.token_var {
            env.remove(token);
        }
    }
    env
}

fn fingerprint(probe: &PlanProbe, profile: Option<&Path>) -> [u8; 32] {
    let mut digest = Sha256::new();
    // Keep caches for different executable or profile choices from being used interchangeably.
    for path in [Some(probe.program.as_path()), profile].into_iter().flatten() {
        digest.update(path.as_os_str().as_encoded_bytes());
        digest.update([0]);
    }
    digest.finalize().into()
}

async fn read_round(dir: &Path, reads: PlanReads, profiles: &Profiles, notes: &mut Vec<&str>) -> Round {
    let _lock = match cache::lock(dir, Instant::now() + ROUND_TIMEOUT).await {
        Ok(lock) => lock,
        Err(error) => {
            notes.push(if error.kind() == std::io::ErrorKind::TimedOut {
                CACHE_BUSY
            } else {
                CACHE_UNAVAILABLE
            });
            return Round::reserved();
        }
    };
    if let Some(round) = cache::read(dir) {
        notes.push(if round.finished() {
            "This report uses the last quota check. Nexus checks at most once a minute."
        } else {
            "The last quota check did not finish. Nexus checks at most once a minute."
        });
        return round;
    }

    // Reserve the cooldown before starting any child. A process that exits mid-read leaves an empty round.
    let mut round = Round::reserved();
    if cache::write(dir, &round).is_err() {
        notes.push(CACHE_UNAVAILABLE);
        return round;
    }

    let (logins, mut results) = reads.into_parts();
    let mut slots = Vec::new();
    slots.resize_with(logins.len(), || None);
    let finished = tokio::time::timeout(ROUND_TIMEOUT, async {
        while let Some((index, plan)) = results.next().await {
            let login = &logins[index];
            slots[index] = Some(cache::Reading::new(plan, login, profiles[login]));
        }
    })
    .await;
    round.plans = slots.into_iter().flatten().collect();
    round.completed(finished.is_err());

    if cache::write(dir, &round).is_err() {
        notes.push("Nexus could not save the quota readings. The cooldown still applies.");
    }
    round
}
