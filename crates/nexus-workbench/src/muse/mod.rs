//! Muse Code sessions and account checks over MSP.

mod account;
mod driver;
mod initialize;
mod launch;
mod redact;
mod session;
mod trust;
mod wire;

pub use account::{Account, ApiKey, read_account};
pub(crate) use driver::Driver;
pub use initialize::initialize;
pub(crate) use launch::{check_payer, launching};
use redact::Redactor;
pub(crate) use trust::{LIMITER, limit_project_settings, scan, things};
use trust::{ProjectCheck, ProjectTrust};
pub use wire::{Connection, Id, Message, RpcError};

use std::time::{Duration, Instant};

use tokio::io::BufReader;

use crate::agent_sandbox::{ProbeChild, ProbeEnd, spawn_prepared_probe};
use crate::process::Spawn;

fn native_history_refusal(start: &crate::driver::Start<'_>) -> Option<&'static str> {
    (start.fork || start.rewind.is_some())
        .then_some("Muse Code cannot fork or rewind its own conversation. Start a new session.")
}

/// Verify billing without opening a session. Use the spawn prepared for the actual run, including its sandbox.
pub async fn check_account(spawn: &Spawn) -> Account {
    check_within(spawn, Duration::from_secs(10)).await
}

async fn check_within(spawn: &Spawn, timeout: Duration) -> Account {
    let deadline = Instant::now() + timeout;
    let mut spawn = spawn.clone();
    crate::agent_launch::remove_mcp_grants(&mut spawn.env);
    for name in [
        crate::orchestra::TOKEN_VAR,
        crate::orchestra::SEND_TOKEN_VAR,
        "NEXUS_SESSION_ID",
        crate::run_mark::RUN_VAR,
    ] {
        nexus_local_agents::remove_env_var(&mut spawn.env, name);
    }
    // Ending this short probe would also interrupt the launcher's background update.
    const NO_UPDATE: &str = "MUSE_NO_AUTO_UPDATE";
    nexus_local_agents::remove_env_var(&mut spawn.env, NO_UPDATE);
    spawn.env.insert(NO_UPDATE.into(), "1".into());
    #[cfg(windows)]
    crate::agent_sandbox::install_windows_probe_jobs();
    let mut child = match spawn_prepared_probe(&spawn, deadline, ProbeEnd::Immediate) {
        Ok(child) => child,
        Err(error) => return Account::NotChecked(format!("The account process did not start. {error}")),
    };
    let result = tokio::time::timeout_at(deadline.into(), exchange(&mut child))
        .await
        .unwrap_or_else(|_| Account::NotChecked("The account process timed out.".into()));
    // End the group before reaping its leader, even if the leader closed its pipes first.
    if let Err(error) = child.kill().await {
        return Account::NotChecked(format!("The account process could not stop. {error}"));
    }
    result
}

async fn exchange(child: &mut ProbeChild) -> Account {
    let (Some(stdin), Some(stdout), Some(mut stderr)) = (child.take_stdin(), child.take_stdout(), child.take_stderr())
    else {
        return Account::NotChecked("The account process has no connection pipes.".into());
    };
    let mut connection = Connection::new(BufReader::new(stdout), stdin);
    let check = async {
        match initialize(&mut connection, &[]).await {
            Ok(()) => read_account(&mut connection).await,
            Err(reason) => Account::NotChecked(reason),
        }
    };
    tokio::pin!(check);
    // Keep stderr draining without collecting any profile or credential details it might contain.
    let mut sink = tokio::io::sink();
    tokio::select! {
        account = &mut check => account,
        _ = tokio::io::copy(&mut stderr, &mut sink) => check.await,
    }
}

#[cfg(all(test, unix))]
mod tests;

#[cfg(all(test, unix))]
pub(crate) mod launch_tests;
