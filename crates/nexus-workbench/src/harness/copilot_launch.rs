use serde_json::Value;

use super::super::{LaunchSteps, SpawnFacts};
use crate::claude_trust::Place;
use crate::driver::{Protocol, Start};
use crate::event::PermissionMode;
use crate::mcp_servers::{SessionMcp, antigravity_grants::nexus_read_only_tools};
use crate::orchestra;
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
    let tools = mcp.app_servers.session_tools;
    let terminal = tools.is_some_and(|tools| tools.terminal);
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
    if let Some(tools) = tools {
        let delivered = orchestra::definitions(tools, false, crate::linked::SubsessionAgents::all());
        let servers = mcp.names();
        args.extend(
            nexus_read_only_tools(terminal)
                .into_iter()
                .filter(|(server, _)| *server == orchestra::SERVER)
                .filter_map(|(_, name)| app_tool_grant(&name, &servers, &delivered)),
        );
    }
}

fn app_tool_grant(name: &str, servers: &[String], delivered: &[Value]) -> Option<String> {
    let server = orchestra::SERVER;
    let qualified = format!("{server}-{name}");
    let mut possible_servers = servers.iter().filter(|server| {
        qualified
            .strip_prefix(server.as_str())
            .is_some_and(|rest| rest.starts_with('-'))
    });
    (possible_servers.next().is_some_and(|candidate| candidate == server)
        && possible_servers.next().is_none()
        && delivered.iter().any(|tool| tool["name"] == name))
    .then(|| format!("--allow-tool={server}({name})"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orchestra::Toolsets;
    use serde_json::json;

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
            let grants = args
                .iter()
                .filter_map(|arg| arg.strip_prefix("--allow-tool=nexus_app("))
                .filter_map(|arg| arg.strip_suffix(')'))
                .collect::<Vec<_>>();
            if let Some(tools) = tools {
                assert_eq!(grants.contains(&"list_sessions"), tools.crew);
                assert!(grants.contains(&"terminal_read"));
                assert!(!grants.contains(&"terminal_run"));
                assert!(!grants.contains(&"start_session"));
            } else {
                assert!(grants.is_empty());
            }
        }
    }

    #[test]
    fn only_terminal_reads_are_granted_and_only_when_the_terminal_is_on() {
        use crate::terminal;

        let read_tools = ["terminal_read", "terminal_list"];
        for tool in terminal::definitions(false) {
            let name = tool["name"].as_str().expect("terminal tool name");
            assert_eq!(tool["annotations"]["readOnlyHint"] == true, read_tools.contains(&name));
        }
        for enabled in [false, true] {
            let mcp = SessionMcp {
                servers: vec![json!({"name":orchestra::SERVER})],
                app_servers: crate::mcp_servers::AppServers {
                    session_tools: Some(Toolsets {
                        terminal: enabled,
                        ..Toolsets::default()
                    }),
                    ..Default::default()
                },
                ..SessionMcp::default()
            };
            let mut args = Vec::new();
            configure_tools(&mut args, PermissionMode::Default, &mcp);
            let mut grants: Vec<_> = args
                .iter()
                .filter_map(|arg| arg.strip_prefix("--allow-tool=nexus_app(terminal_"))
                .collect();
            grants.sort_unstable();
            assert_eq!(grants, if enabled { &["list)", "read)"][..] } else { &[] });
        }
    }

    #[test]
    fn grants_need_a_unique_mounted_server_and_a_delivered_tool() {
        let delivered = [json!({"name":"read-note"}), json!({"name":"list_sessions"})];
        let mut servers = vec!["nexus_app".into()];
        assert_eq!(
            app_tool_grant("read-note", &servers, &delivered).as_deref(),
            Some("--allow-tool=nexus_app(read-note)")
        );
        servers.push("nexus_app-read".into());
        assert_eq!(app_tool_grant("read-note", &servers, &delivered), None);
        assert_eq!(app_tool_grant("unknown", &servers, &delivered), None);
        assert_eq!(
            app_tool_grant("list_sessions", &servers, &delivered).as_deref(),
            Some("--allow-tool=nexus_app(list_sessions)")
        );
    }
}
