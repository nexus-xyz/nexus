//! This computer's id and name, and who pays for a session whose payer is fixed.
use crate::Result;
use crate::event::{SessionAgent, Via};
use nexus_client::local_agents::Login;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BillingPayer {
    Plan,
    ApiKey,
    Gateway,
}

/// Refuse a changed authentication type before the host opens or resumes a billable session.
pub async fn check_launch_payer(
    request: &crate::LaunchRequest,
    program: PathBuf,
    mut env: HashMap<String, String>,
) -> Result<()> {
    if let Some(dir) = crate::accounts::config_dir(request.account_dir.as_deref())
        && let Some(variable) = crate::accounts::account_variable(request.agent)
    {
        env.insert(variable.into(), dir.to_string_lossy().into_owned());
    }
    check_spawn_payer(
        request.required_payer,
        request.agent,
        request.via,
        program,
        env,
        request.cwd.clone(),
    )
    .await
}

pub(crate) async fn check_spawn_payer(
    payer: Option<BillingPayer>,
    agent: SessionAgent,
    via: Via,
    program: PathBuf,
    mut env: HashMap<String, String>,
    cwd: PathBuf,
) -> Result<()> {
    let Some(payer) = payer else {
        return Ok(());
    };
    if payer == BillingPayer::Gateway {
        return if via == Via::Nexus {
            Ok(())
        } else {
            Err("This session's selected payer no longer matches its route.".into())
        };
    }
    if via != Via::Subscription {
        return Err("This session's selected payer no longer matches its route.".into());
    }
    let agent = agent.coding().ok_or("This agent cannot use direct provider billing.")?;
    crate::agent_launch::remove_mcp_grants(&mut env);
    let checked =
        nexus_task::spawn_blocking(move || nexus_client::local_agents::check_login(agent, &program, &env, &cwd))
            .await
            .map_err(|_| "Could not verify this computer's provider sign-in.")?;
    // A check that gave no answer in time does not stop the start: the agent's own sign-in error says what is wrong.
    let login = match checked {
        Some(nexus_client::local_agents::LoginCheck::NoAnswer) => return Ok(()),
        Some(nexus_client::local_agents::LoginCheck::Read(login)) => login,
        None => Login::Unknown,
    };
    if matches!(
        (payer, login),
        (BillingPayer::Plan, Login::Plan) | (BillingPayer::ApiKey, Login::ApiKey)
    ) {
        Ok(())
    } else {
        Err("The provider sign-in changed. Restore this session's selected billing on the computer before continuing. Nexus did not switch who pays.".into())
    }
}
