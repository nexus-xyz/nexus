use std::sync::{Arc, OnceLock};

use futures::future::BoxFuture;

use super::{Account, Driver, ProjectCheck, ProjectTrust, Redactor, check_account, native_history_refusal};
use crate::computer::BillingPayer;
use crate::driver::{Protocol, Start, check_mode};
use crate::event::SessionAgent;
use crate::harness::{LaunchSteps, Launching, SpawnFacts, StderrFilter};
use crate::mcp_servers::SessionMcp;
use crate::process::Spawn;

pub(crate) fn check_payer(payer: Option<BillingPayer>) -> Result<(), String> {
    match payer {
        None | Some(BillingPayer::Plan) => Ok(()),
        Some(_) => Err("This session's selected payer no longer matches its route.".into()),
    }
}

pub(crate) fn launching(start: &Start) -> Launching {
    let project = Arc::new(OnceLock::new());
    Launching {
        protocol: Box::new(Driver::new(start, project.clone())),
        steps: Some(Box::new(Steps {
            trust: ProjectTrust::default(),
            project,
        })),
    }
}

struct Steps {
    trust: ProjectTrust,
    project: Arc<OnceLock<ProjectCheck>>,
}

impl LaunchSteps for Steps {
    fn refuse_start<'a>(
        &self,
        start: &Start,
        _project: &dyn Fn() -> crate::claude_trust::Place<'a>,
    ) -> Result<(), String> {
        check_mode(SessionAgent::Muse, start.mode, None)?;
        native_history_refusal(start).map_or(Ok(()), |error| Err(error.into()))
    }

    fn prepare_spawn(
        &mut self,
        spawn: &mut Spawn,
        _protocol: &mut dyn Protocol,
        facts: &SpawnFacts<'_>,
    ) -> Result<(), String> {
        self.trust = facts
            .project_settings_limited
            .map(ProjectTrust::from_limited)
            .unwrap_or_default();
        let terminal = facts
            .session_mcp
            .app_servers
            .session_tools
            .is_some_and(|tools| tools.terminal);
        self.trust.configure(spawn, terminal);
        Ok(())
    }

    fn stderr_filter(&self, mcp: &SessionMcp) -> Option<StderrFilter> {
        let redactor = Redactor::new(mcp);
        let mut pending = Vec::new();
        Some(Box::new(move |bytes, end| redactor.stderr(&mut pending, bytes, end)))
    }

    fn before_spawn<'a>(
        &'a mut self,
        spawn: &'a Spawn,
        prepared: &'a Spawn,
    ) -> Option<BoxFuture<'a, Result<(), String>>> {
        Some(Box::pin(async move {
            let project = ProjectCheck::new(self.trust, spawn.cwd.clone(), &spawn.env);
            project.check_on_worker().await?;
            let account = check_account(prepared).await;
            if !matches!(account, Account::Subscription { .. }) {
                return Err(account.to_string());
            }
            // The account probe can take time. Check again before the session process starts.
            project.check_on_worker().await?;
            let _ = self.project.set(project);
            Ok(())
        }))
    }

    fn kills_when_closed_early(&self) -> bool {
        // A process stuck during startup may never read EOF.
        true
    }
}
