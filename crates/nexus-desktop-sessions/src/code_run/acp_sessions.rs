//! The engine's custom agents ([`nexus_host::custom_agents`]) as this app's sessions.

use nexus_host::custom_agents::CustomSession;
use nexus_remote::engine::Engine;
use tokio::runtime::Handle;

use super::{CodeRunner, GpuiHost, LocalSession, acp_account::DesktopAccess, local_session_projection};

pub use nexus_host::custom_agents::AcpProfileStatus;

pub type AcpRunner = nexus_host::custom_agents::AcpRunner<DesktopAccess>;

impl CodeRunner {
    pub fn acp_runner(&self) -> Option<AcpRunner> {
        runner_for(&self.host, &self.api, &self.runtime)
    }
}

pub(super) fn runner_for(host: &GpuiHost, api: &Engine, runtime: &Handle) -> Option<AcpRunner> {
    let adapter = host.acp_proposals.as_ref().ok()?.clone();
    Some(AcpRunner::new(adapter, api.workbench().clone(), runtime.clone()))
}

impl GpuiHost {
    pub(super) fn approved_acp_profiles(&self) -> Result<serde_json::Value, String> {
        let adapter = self
            .acp_proposals
            .as_ref()
            .map_err(|_| nexus_workbench::local_acp::LOCAL_ONLY)?;
        let entries = adapter.approved()?;
        Ok(serde_json::json!({"profiles": entries.into_iter().map(|entry| {
            serde_json::json!({
                "id": entry.id.to_string(), "name": entry.name,
                "launchable": entry.launchable(), "reason": entry.reason,
            })
        }).collect::<Vec<_>>() }))
    }
}

/// A custom session as a list of this app shows it. The sidebar names an agent only while it is approved.
pub(super) fn session_row(row: CustomSession, sidebar: bool) -> LocalSession {
    let mut session = local_session_projection::session(row.thread);
    if sidebar {
        session.profile_name = Some(row.profile_name.unwrap_or(crate::code::CUSTOM_AGENT_LABEL.into()));
    } else if row.profile_name.is_some() {
        session.profile_name = row.profile_name;
    }
    session.profile_icon = row.profile_icon;
    session
}

#[cfg(all(test, target_os = "linux"))]
#[path = "acp_runs_tests.rs"]
pub(super) mod tests;
