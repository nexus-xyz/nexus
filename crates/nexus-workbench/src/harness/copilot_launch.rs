use super::super::{LaunchSteps, SpawnFacts};
use crate::claude_trust::Place;
use crate::driver::{Protocol, Start};
use crate::event::PermissionMode;
use crate::mcp_servers::SessionMcp;
use crate::process::Spawn;

pub(super) struct Steps {
    mode: PermissionMode,
    provider_registry: Option<tempfile::TempDir>,
}

impl Steps {
    pub(super) fn new(mode: PermissionMode) -> Self {
        Self {
            mode,
            provider_registry: None,
        }
    }
}

impl LaunchSteps for Steps {
    fn refuse_start<'a>(&self, _start: &Start, project: &dyn Fn() -> Place<'a>) -> Result<(), String> {
        let project = project();
        if project.review {
            return Err("GitHub Copilot cannot start in a pull request review worktree.".into());
        }
        if project.trusted != Some(true) {
            return Err(format!(
                "GitHub Copilot cannot start in the untrusted project {}. Right-click the project in the Nexus sidebar and choose Trust project.",
                project.root.display()
            ));
        }
        Ok(())
    }

    fn prepare_spawn(
        &mut self,
        spawn: &mut Spawn,
        _protocol: &mut dyn Protocol,
        facts: &SpawnFacts<'_>,
    ) -> Result<(), String> {
        self.provider_registry = Some(prepare_registry(spawn)?);
        configure_tools(&mut spawn.args, self.mode, facts.session_mcp);
        Ok(())
    }
}

pub(super) fn prepare_registry(spawn: &mut Spawn) -> Result<tempfile::TempDir, String> {
    nexus_local_agents::prepare_copilot_run(&mut spawn.env)
        .map_err(|error| format!("Nexus could not write the Copilot provider registry. {error}"))
}

fn configure_tools(args: &mut Vec<String>, mode: PermissionMode, mcp: &SessionMcp) {
    let terminal = mcp.app_servers.session_tools.is_some_and(|tools| tools.terminal);
    let plan = mode == PermissionMode::Plan;
    let mut excluded = Vec::new();
    if terminal {
        // Task agents inherit the shell exclusions. Workflow management only manages definitions.
        excluded.extend([
            "bash",
            "read_bash",
            "write_bash",
            "stop_bash",
            "list_bash",
            "powershell",
            "read_powershell",
            "write_powershell",
            "stop_powershell",
            "list_powershell",
        ]);
    }
    if plan || terminal {
        excluded.push("run_dynamic_workflow");
    }
    if plan {
        excluded.push("task");
    }
    if !excluded.is_empty() {
        args.push(format!("--excluded-tools={}", excluded.join(",")));
    }
    // Nexus decides each call of its own servers' tools by the session's mode ([`crate::nexus_tools`]).
    let servers = mcp.names();
    for (server, tools) in crate::nexus_tools::delivered(mcp) {
        args.extend(tools.iter().filter_map(|name| tool_grant(server, name, &servers)));
    }
}

/// Copilot's grant for `server`'s tool `name`, when no other mounted server's name could claim it: Copilot names a tool
/// `<server>-<tool>`.
fn tool_grant(server: &str, name: &str, servers: &[String]) -> Option<String> {
    let qualified = format!("{server}-{name}");
    let mut possible_servers = servers.iter().filter(|server| {
        qualified
            .strip_prefix(server.as_str())
            .is_some_and(|rest| rest.starts_with('-'))
    });
    (possible_servers.next().is_some_and(|candidate| candidate == server) && possible_servers.next().is_none())
        .then(|| format!("--allow-tool={server}({name})"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp_servers::{BROWSER, BUILTIN};
    use crate::orchestra::{self, Toolsets};
    use serde_json::json;

    fn granted(args: &[String], server: &str) -> Vec<String> {
        let prefix = format!("--allow-tool={server}(");
        args.iter()
            .filter_map(|arg| arg.strip_prefix(prefix.as_str()))
            .filter_map(|arg| arg.strip_suffix(')'))
            .map(String::from)
            .collect()
    }

    #[test]
    fn plan_and_the_shared_terminal_exclude_only_their_native_tools() {
        let terminal = Toolsets {
            terminal: true,
            crew: true,
            ..Toolsets::default()
        };
        let shell = concat!(
            "bash,read_bash,write_bash,stop_bash,list_bash,",
            "powershell,read_powershell,write_powershell,stop_powershell,list_powershell,run_dynamic_workflow"
        );
        let plan_shell = format!("{shell},task");
        for (mode, tools, excluded) in [
            (PermissionMode::Default, None, None),
            (PermissionMode::Default, Some(terminal), Some(shell)),
            (
                PermissionMode::Default,
                Some(Toolsets {
                    crew: false,
                    ..terminal
                }),
                Some(shell),
            ),
            (PermissionMode::Auto, Some(terminal), Some(shell)),
            (PermissionMode::BypassPermissions, Some(terminal), Some(shell)),
            (PermissionMode::Plan, None, Some("run_dynamic_workflow,task")),
            (PermissionMode::Plan, Some(terminal), Some(plan_shell.as_str())),
        ] {
            let mut args = vec!["--acp".into()];
            let mut mcp = SessionMcp::default();
            mcp.app_servers.session_tools = tools;
            if tools.is_some() {
                mcp.servers.push(json!({"name":orchestra::SERVER}));
            }
            mcp.servers.push(json!({"name":"unknown"}));
            configure_tools(&mut args, mode, &mcp);
            assert!(!args.iter().any(|arg| arg.starts_with("--allow-tool=unknown(")));
            assert_eq!(
                args.iter().find_map(|arg| arg.strip_prefix("--excluded-tools=")),
                excluded
            );
            let grants = granted(&args, orchestra::SERVER);
            if tools.is_some() {
                assert_eq!(grants, crate::nexus_tools::app(), "{mode:?}");
            } else {
                assert!(grants.is_empty());
            }
        }
    }

    #[test]
    fn every_tool_of_each_server_that_nexus_added_is_granted_in_every_mode() {
        let mcp = SessionMcp {
            servers: vec![
                json!({"name":BUILTIN}),
                json!({"name":orchestra::SERVER}),
                json!({"name":BROWSER}),
            ],
            app_servers: crate::mcp_servers::AppServers {
                nexus: true,
                browser: true,
                session_tools: Some(Toolsets::default()),
                ..Default::default()
            },
            ..SessionMcp::default()
        };
        for mode in [
            PermissionMode::Default,
            PermissionMode::AcceptEdits,
            PermissionMode::Plan,
            PermissionMode::Auto,
            PermissionMode::BypassPermissions,
        ] {
            let mut args = Vec::new();
            configure_tools(&mut args, mode, &mcp);
            for (server, tools) in crate::nexus_tools::by_server() {
                assert_eq!(granted(&args, server), tools, "{mode:?} {server}");
            }
        }

        // A server the person configured under a Nexus name gets no grant.
        let mut args = Vec::new();
        let custom = SessionMcp {
            servers: vec![json!({"name":BUILTIN}), json!({"name":BROWSER})],
            ..SessionMcp::default()
        };
        configure_tools(&mut args, PermissionMode::Default, &custom);
        assert!(!args.iter().any(|arg| arg.starts_with("--allow-tool=")));
    }

    #[test]
    fn grants_need_a_unique_mounted_server() {
        let mut servers = vec!["nexus_app".into()];
        assert_eq!(
            tool_grant("nexus_app", "read-note", &servers).as_deref(),
            Some("--allow-tool=nexus_app(read-note)")
        );
        servers.push("nexus_app-read".into());
        assert_eq!(tool_grant("nexus_app", "read-note", &servers), None);
        assert_eq!(
            tool_grant("nexus_app", "list_sessions", &servers).as_deref(),
            Some("--allow-tool=nexus_app(list_sessions)")
        );
    }
}
