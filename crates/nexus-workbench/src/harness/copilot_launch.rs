use std::path::Path;

use crate::driver;
use crate::event::PermissionMode;
use crate::harness::ToolNames;
use crate::mcp_servers::{BROWSER, BUILTIN, SessionMcp, nexus_read_only_tools};
use crate::orchestra::{self, Toolsets};
use crate::process::Spawn;

#[cfg(test)]
const INSTRUCTION_DIRS: &str = "COPILOT_CUSTOM_INSTRUCTIONS_DIRS";

pub(crate) fn configure(spawn: &mut Spawn, mode: PermissionMode, mcp: &SessionMcp, dir: &Path) -> std::io::Result<()> {
    let tools = mcp.app_servers.session_tools;
    configure_tools(&mut spawn.args, mode, tools);
    let mut text = driver::session_tool_instructions_for(ToolNames::ServerQualified, tools);
    for server in [BUILTIN, BROWSER, orchestra::SERVER] {
        text = text.replace(&format!("{server}__"), &format!("{server}-"));
    }
    let dir = dir.canonicalize()?;
    std::fs::write(dir.join("nexus.instructions.md"), text)?;
    nexus_local_agents::extend_copilot_instruction_dirs(&mut spawn.env, &dir);
    Ok(())
}

fn configure_tools(args: &mut Vec<String>, mode: PermissionMode, tools: Option<Toolsets>) {
    let terminal = tools.is_some_and(|tools| tools.terminal);
    let plan = mode == PermissionMode::Plan;
    let mut excluded = Vec::new();
    if terminal {
        excluded.extend(["bash", "read_bash", "stop_bash", "list_bash"]);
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
        for (server, name) in nexus_read_only_tools(terminal) {
            if server == orchestra::SERVER && delivered.iter().any(|tool| tool["name"] == name.as_str()) {
                args.push(format!("--allow-tool={server}({name})"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
                Some("bash,read_bash,stop_bash,list_bash,run_dynamic_workflow"),
            ),
            (
                PermissionMode::Default,
                Some(Toolsets {
                    crew: false,
                    ..terminal
                }),
                Some("bash,read_bash,stop_bash,list_bash,run_dynamic_workflow"),
            ),
            (PermissionMode::Plan, None, Some("run_dynamic_workflow,task")),
            (
                PermissionMode::Plan,
                Some(terminal),
                Some("bash,read_bash,stop_bash,list_bash,run_dynamic_workflow,task"),
            ),
        ] {
            let mut args = vec!["--acp".into()];
            configure_tools(&mut args, mode, tools);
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
        configure(&mut spawn, PermissionMode::Default, &mcp, run.path()).expect("configure Copilot");
        let path = run.path().canonicalize().expect("run path");
        assert_eq!(
            spawn.env[INSTRUCTION_DIRS],
            format!("/person/one,/person/two,{}", path.display())
        );
        let contents = std::fs::read_to_string(path.join("nexus.instructions.md")).expect("run instructions");
        assert!(contents.contains("nexus_app-terminal_run"));
        assert!(
            std::fs::read_dir(project.path())
                .expect("read project")
                .next()
                .is_none()
        );
    }
}
