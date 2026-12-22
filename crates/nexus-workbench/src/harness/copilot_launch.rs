use std::path::Path;

use crate::driver;
use crate::event::PermissionMode;
use crate::harness::ToolNames;
use crate::mcp_servers::{BROWSER, BUILTIN, SessionMcp};
use crate::orchestra::{self, Toolsets};
use crate::process::Spawn;

const INSTRUCTION_DIRS: &str = "COPILOT_CUSTOM_INSTRUCTIONS_DIRS";

pub(crate) fn configure(
    spawn: &mut Spawn,
    mode: PermissionMode,
    mcp: &SessionMcp,
    dir: &Path,
    memory: Option<&str>,
) -> std::io::Result<()> {
    let tools = mcp.app_servers.session_tools;
    configure_tools(&mut spawn.args, mode, tools);
    let mut text = driver::session_tool_instructions_for(ToolNames::ServerQualified, tools);
    crate::startup_memory::append(&mut text, memory);
    for server in [BUILTIN, BROWSER, orchestra::SERVER] {
        text = text.replace(&format!("{server}__"), &format!("{server}-"));
    }
    let dir = dir.canonicalize()?;
    std::fs::write(dir.join("AGENTS.md"), text)?;
    let dirs = spawn.env.entry(INSTRUCTION_DIRS.into()).or_default();
    if !dirs.is_empty() {
        dirs.push(',');
    }
    dirs.push_str(&dir.to_string_lossy());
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
        for tool in orchestra::definitions(tools, false, crate::linked::SubsessionAgents::all()) {
            if tool["annotations"]["readOnlyHint"] == true
                && let Some(name) = tool["name"].as_str()
            {
                args.push(format!("--allow-tool={}({name})", orchestra::SERVER));
            }
        }
    }
}
