use std::path::Path;

use serde_json::Value;

use crate::driver;
use crate::event::PermissionMode;
use crate::harness::ToolNames;
use crate::mcp_servers::{BROWSER, BUILTIN, SessionMcp, nexus_read_only_tools};
use crate::orchestra;
use crate::process::Spawn;

#[cfg(test)]
const INSTRUCTION_DIRS: &str = "COPILOT_CUSTOM_INSTRUCTIONS_DIRS";

pub(crate) fn configure(
    spawn: &mut Spawn,
    mode: PermissionMode,
    mcp: &SessionMcp,
    dir: &Path,
    memory: Option<&str>,
) -> std::io::Result<()> {
    let tools = mcp.app_servers.session_tools;
    configure_tools(&mut spawn.args, mode, mcp);
    let mut text = driver::session_tool_instructions_for(ToolNames::ServerQualified, tools);
    crate::startup_memory::append(&mut text, memory);
    for server in [BUILTIN, BROWSER, orchestra::SERVER] {
        text = text.replace(&format!("{server}__"), &format!("{server}-"));
    }
    let dir = dir.canonicalize()?;
    std::fs::write(dir.join("nexus.instructions.md"), text)?;
    nexus_local_agents::extend_copilot_instruction_dirs(&mut spawn.env, &dir);
    Ok(())
}

fn configure_tools(args: &mut Vec<String>, mode: PermissionMode, mcp: &SessionMcp) {
    let tools = mcp.app_servers.session_tools;
    let terminal = tools.is_some_and(|tools| tools.terminal);
    let plan = mode == PermissionMode::Plan;
    let mut excluded = Vec::new();
    if terminal {
        // Task agents inherit the shell exclusions. Workflow management only manages definitions.
        excluded.extend(["bash", "read_bash", "write_bash", "stop_bash", "list_bash"]);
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
    (super::split_mcp_title(&qualified, servers) == Some((server, name))
        && delivered.iter().any(|tool| tool["name"] == name))
    .then(|| format!("--allow-tool={server}({name})"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orchestra::Toolsets;
    use serde_json::json;
    use std::collections::HashMap;

    #[test]
    fn plan_and_the_shared_terminal_exclude_only_their_native_tools() {
        let terminal = Toolsets {
            terminal: true,
            crew: true,
            ..Toolsets::default()
        };
        for (mode, tools, excluded) in [
            (PermissionMode::Default, None, None),
            (
                PermissionMode::Default,
                Some(terminal),
                Some("bash,read_bash,write_bash,stop_bash,list_bash,run_dynamic_workflow"),
            ),
            (
                PermissionMode::Default,
                Some(Toolsets {
                    crew: false,
                    ..terminal
                }),
                Some("bash,read_bash,write_bash,stop_bash,list_bash,run_dynamic_workflow"),
            ),
            (
                PermissionMode::Auto,
                Some(terminal),
                Some("bash,read_bash,write_bash,stop_bash,list_bash,run_dynamic_workflow"),
            ),
            (
                PermissionMode::BypassPermissions,
                Some(terminal),
                Some("bash,read_bash,write_bash,stop_bash,list_bash,run_dynamic_workflow"),
            ),
            (PermissionMode::Plan, None, Some("run_dynamic_workflow,task")),
            (
                PermissionMode::Plan,
                Some(terminal),
                Some("bash,read_bash,write_bash,stop_bash,list_bash,run_dynamic_workflow,task"),
            ),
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

    #[test]
    fn instructions_use_the_cli_names_in_a_separate_run_directory() {
        let run = tempfile::tempdir().expect("run directory");
        let project = tempfile::tempdir().expect("project directory");
        let mut spawn = Spawn {
            program: "copilot".into(),
            args: vec!["--acp".into()],
            env: HashMap::from([(INSTRUCTION_DIRS.into(), "/person/one,/person/two".into())]),
            cwd: project.path().into(),
        };
        let mut mcp = SessionMcp::default();
        mcp.app_servers.session_tools = Some(Toolsets {
            terminal: true,
            ..Toolsets::default()
        });
        configure(
            &mut spawn,
            PermissionMode::Default,
            &mcp,
            run.path(),
            Some("Use `nexus__recall` to read the seeded memory note."),
        )
        .expect("configure Copilot");
        let path = run.path().canonicalize().expect("run path");
        assert_eq!(
            spawn.env[INSTRUCTION_DIRS],
            format!("/person/one,/person/two,{}", path.display())
        );
        let contents = std::fs::read_to_string(path.join("nexus.instructions.md")).expect("run instructions");
        assert!(contents.contains("nexus_app-terminal_run"));
        assert!(contents.contains("Use `nexus-recall` to read the seeded memory note."));
        assert!(
            std::fs::read_dir(project.path())
                .expect("read project")
                .next()
                .is_none()
        );
    }
}
