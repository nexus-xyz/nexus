//! The memory tools approved for one local ACP run.

use std::sync::Arc;

use nexus_agent_memory::{Repository, Source, Store, tools};
use serde_json::Value;
use tokio::sync::watch;

use super::{Run, Start};
use crate::{
    Result, Workbench,
    acp::AppHttp,
    acp_profile::{ApprovedProfile, RunApproval, ToolGroup},
    driver::Protocol,
    harness::AppTools,
    mcp_servers::{AppServers, SessionMcp},
    orchestra::{self, Grant, Toolsets},
    process::Spawn,
};

const TURN_OFF_TOOLS: &str = "Turn off Nexus tools for this local ACP profile.";
const MEMORY_UNAVAILABLE: &str = "Shared memory is unavailable for this local ACP session.";

pub(super) fn reviewed_toolsets(profile: &ApprovedProfile<'_>) -> Result<Toolsets> {
    let declaration = profile.declaration();
    if !declaration.tools_enabled {
        return Ok(Toolsets::default());
    }
    let mut memory = false;
    for group in &declaration.tools {
        match group {
            ToolGroup::Memory => memory = true,
            ToolGroup::Subsessions | ToolGroup::Terminal | ToolGroup::App => return Err(TURN_OFF_TOOLS.into()),
        }
    }
    if !memory {
        return Err(TURN_OFF_TOOLS.into());
    }
    Ok(Toolsets {
        memory,
        ..Toolsets::default()
    })
}

pub(crate) struct Access {
    grant: Grant,
    app: &'static AppHttp,
    tool_access: orchestra::AppToolAccess,
    approval: RunApproval,
    run: Arc<Run>,
    stopping: watch::Receiver<bool>,
    store: Option<Store>,
    project_id: String,
    repository: Option<Repository>,
    source: Source,
}

impl Access {
    pub(super) fn for_run(
        wb: &Workbench,
        start: &Start<'_>,
        run: Arc<Run>,
        history: &crate::Store,
        spawn: &Spawn,
        toolsets: Toolsets,
        stopping: watch::Receiver<bool>,
    ) -> Result<Option<Self>> {
        if !toolsets.memory {
            return Ok(None);
        }
        let AppTools::AcpHttp(app) = start.harness().app_tools() else {
            return Err(TURN_OFF_TOOLS.into());
        };
        let mut grant = Grant::new();
        let tool_access = (app.tool_access)(spawn);
        grant.toolsets = tool_access.restrict(toolsets);
        let project_id = run.project_id(history)?;
        let store = wb.config().memory.and_then(|store| {
            let generation = store.enable_generation().ok().flatten()?;
            store
                .copy_mark()
                .is_none()
                .then(|| store.for_enable_generation(generation))
        });
        let repository = store.as_ref().and_then(|_| Repository::discover(&spawn.cwd));
        let source = Source::Session {
            agent: start.profile.id().to_string(),
            session: run.id().to_owned(),
        };
        Ok(Some(Self {
            grant,
            app,
            tool_access,
            approval: start.profile.run_approval()?,
            run,
            stopping,
            store,
            project_id,
            repository,
            source,
        }))
    }

    pub(crate) fn grant(&self) -> &Grant {
        &self.grant
    }

    pub(super) async fn attach(&self, wb: &Workbench, driver: &mut crate::acp::Driver) {
        let Ok(port) = wb.orchestra().await else {
            return;
        };
        let server = orchestra::acp_http_server(&self.grant, port);
        driver.session_mcp(SessionMcp {
            servers: vec![server],
            app_servers: AppServers {
                session_tools: Some(self.grant.toolsets),
                tool_access: self.tool_access,
                ..AppServers::default()
            },
            ..SessionMcp::default()
        });
        driver.use_app_http(self.app);
    }

    fn with_owner<T>(&self, wb: &Workbench, call: impl FnOnce() -> Option<T>) -> Option<T> {
        if *self.stopping.borrow() {
            return None;
        }
        wb.custom_acp_history()
            .with_dispatch_owner(&self.run, call)
            .ok()
            .flatten()
    }

    fn with_approval<T>(&self, call: impl FnOnce() -> T) -> Option<T> {
        self.approval
            .while_current(|| {
                let stopping = *self.stopping.borrow();
                (!stopping).then(call)
            })
            .flatten()
    }

    pub(crate) fn while_current<T>(&self, wb: &Workbench, call: impl FnOnce() -> T) -> Option<T> {
        self.with_owner(wb, || self.with_approval(call))
    }

    pub(crate) fn call(&self, wb: &Workbench, name: &str, args: &Value) -> Option<Result<Value>> {
        self.with_owner(wb, || {
            // Launch takes the Workbench store before the approval transaction.
            let sharing = wb.memory_sharing(&self.project_id);
            self.with_approval(|| self.call_memory(sharing, name, args))
        })
    }

    fn call_memory(&self, sharing: Result<nexus_agent_memory::Sharing>, name: &str, args: &Value) -> Result<Value> {
        let store = self
            .store
            .as_ref()
            .filter(|store| matches!(store.enabled(), Ok(true)))
            .ok_or(MEMORY_UNAVAILABLE)?;
        let stopping = self.stopping.clone();
        tools::Session {
            store: store.clone(),
            repository: self.repository.clone(),
            source: self.source.clone(),
            sharing: sharing?,
            copy: false,
        }
        .call_bounded(name, args, std::time::Duration::from_secs(1), move || {
            if *stopping.borrow() {
                return Err(std::io::Error::other(MEMORY_UNAVAILABLE));
            }
            Ok(())
        })
    }
}
