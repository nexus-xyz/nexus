//! Muse Code sessions and account checks over MSP.

mod account;
mod driver;
mod initialize;
mod redact;
mod session;
mod trust;
mod wire;

pub use account::{Account, ApiKey, read_account};
pub(crate) use driver::Driver;
pub use initialize::initialize;
pub(crate) use redact::Redactor;
pub use trust::ProjectCheck;
pub(crate) use trust::{ProjectTrust, hooks_refusal, scan, turned_on};
pub use wire::{Connection, Id, Message, RpcError};

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use nexus_agents::Agent;
use tokio::io::BufReader;

use crate::agent_sandbox::{ProbeChild, ProbeEnd, spawn_probe};
use crate::event::SessionAgent;
use crate::process::Spawn;

/// Run a model-free account check with the same billing environment as a subscription session.
pub async fn check_account(program: &Path, cwd: &Path, env: HashMap<String, String>) -> Account {
    check_within(program, cwd, env, Duration::from_secs(10)).await
}

async fn check_within(program: &Path, cwd: &Path, mut env: HashMap<String, String>, timeout: Duration) -> Account {
    let deadline = Instant::now() + timeout;
    let overrides = Agent::Muse.entry().billing.plan_overrides;
    env.retain(|name, _| {
        !overrides
            .iter()
            .any(|&key| name == key || cfg!(windows) && name.eq_ignore_ascii_case(key))
    });
    // The probe stops the whole process group, which would also kill the launcher's background update.
    env.insert("MUSE_NO_AUTO_UPDATE".into(), "1".into());
    let spawn = Spawn {
        program: program.into(),
        args: vec!["serve".into()],
        cwd: cwd.into(),
        env,
    };
    #[cfg(windows)]
    crate::agent_sandbox::install_windows_probe_jobs();
    let mut child = match spawn_probe(&spawn, SessionAgent::Muse, deadline, ProbeEnd::Immediate).await {
        Ok(child) => child,
        Err(error) => return Account::NotChecked(format!("Nexus could not start Muse Code. {error}")),
    };
    let result = tokio::time::timeout_at(deadline.into(), exchange(&mut child))
        .await
        .unwrap_or_else(|_| Account::NotChecked("The Muse Code account check timed out.".into()));
    // End the group before reaping its leader, even if the leader closed its pipes first.
    if let Err(error) = child.kill().await {
        return Account::NotChecked(format!("Nexus could not stop the Muse Code account check. {error}"));
    }
    result
}

async fn exchange(child: &mut ProbeChild) -> Account {
    let (Some(stdin), Some(stdout), Some(mut stderr)) = (child.take_stdin(), child.take_stdout(), child.take_stderr())
    else {
        return Account::NotChecked("Nexus could not open the Muse Code connection pipes.".into());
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
