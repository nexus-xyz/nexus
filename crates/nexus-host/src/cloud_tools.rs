//! The Nexus tools of a cloud machine's agents: the built-in `nexus` MCP server, served by this binary
//! (`nexus-host --mcp`, [`crate::mcp`]), as the desktop app and a person's own server give theirs.
//!
//! Every session is told to publish pages with the `nexus` server's `createPage` and `writePageVersion`
//! (`page-instructions.txt`). On the desktop app's service and on a server the host hands its agents that server through
//! [`crate::app_relay::AppTools`], with the app's socket for the pull request tools, `request_secret` and the browser.
//! A cloud machine has no app attached: a cloud session starts from any device and keeps running with none of them
//! open. So its agents get the Gateway tools alone, signed in as the machine (its own token, which the agent already
//! holds on the Gateway route, and which `NEXUS_MACHINE_TOKEN_SCOPE` holds to its machine), and nothing that would need
//! a device. The tools are the same ones (`nexus_client::mcp`): no second CLI in the image and no tool server on
//! Gateway.
//!
//! A server named `nexus` in the machine's `mcp.json` wins, as a Settings server of that name does on the desktop. Inside
//! a native session the server also gets the session's fence, so its connector writes are the lease's: Codex passes a
//! stdio server only the variables it names.

use std::path::Path;

use nexus_workbench::event::SessionAgent;
use nexus_workbench::mcp_servers::{self, McpServer, SessionMcp};

/// What an agent on a cloud machine starts with for the built-in server: arguments to put before its own, variables to
/// add to its environment, and the server's name for the session's attribution.
#[derive(Debug, Default, PartialEq)]
pub struct CloudTools {
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub names: Vec<String>,
    pub session: SessionMcp,
}

/// The built-in server for `agent` on the cloud machine whose host is `program`, signed in to `gateway` with `token`.
/// `taken` are the server names the machine's `mcp.json` already gives the agent; `fence` is the native session's fence
/// (empty outside one). Only agents that take servers at process launch get an entry here.
pub fn launch(
    agent: SessionAgent,
    program: &Path,
    host_dir: &Path,
    gateway: &str,
    token: &str,
    taken: &[String],
    fence: &[(String, String)],
) -> CloudTools {
    // Cloud machines have no app socket to start ACP session servers.
    if mcp_servers::in_session(agent) {
        return CloudTools {
            session: SessionMcp {
                cloud_without_tools: true,
                ..SessionMcp::default()
            },
            ..CloudTools::default()
        };
    }
    let named = taken
        .iter()
        .map(|name| McpServer {
            name: name.clone(),
            enabled: true,
            command: None,
            args: Vec::new(),
            url: None,
            secrets: Vec::new(),
            tool_timeout_sec: None,
            plugin: None,
        })
        .collect::<Vec<_>>();
    let Some((mut server, mut values)) = mcp_servers::builtin(&named, &program.to_string_lossy(), gateway, token)
    else {
        return CloudTools::default();
    };
    server
        .args
        .push(format!("{}{}", crate::mcp::REDACTION_DIR_ARG, host_dir.display()));
    mcp_servers::with_fence(&mut server, &mut values, fence);
    let (args, env) = mcp_servers::launch(agent, std::slice::from_ref(&server), &values);
    if args.is_empty() {
        return CloudTools::default();
    }
    CloudTools {
        args,
        env,
        names: vec![server.name],
        session: SessionMcp::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexus_workbench::mcp_servers::{SERVE_ARG, TOKEN_VAR, URL_VAR};

    const PROGRAM: &str = "/home/nexus/.nexus/bin/nexus-host";

    fn tools(agent: SessionAgent, taken: &[&str], fence: &[(&str, &str)]) -> CloudTools {
        let taken: Vec<String> = taken.iter().map(|name| name.to_string()).collect();
        let fence: Vec<(String, String)> = fence.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        launch(
            agent,
            Path::new(PROGRAM),
            Path::new("/home/nexus/.nexus/host"),
            "https://api.nexus.test",
            "nx_machine",
            &taken,
            &fence,
        )
    }

    fn value<'a>(env: &'a [(String, String)], name: &str) -> Option<&'a str> {
        env.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
    }

    #[test]
    fn claude_code_gets_the_host_as_the_nexus_server_signed_in_as_the_machine() {
        let tools = tools(SessionAgent::Claude, &[], &[]);
        assert_eq!(tools.names, ["nexus"]);
        let config = tools.args.join(" ");
        assert!(config.contains("--mcp-config"), "{config}");
        assert!(config.contains(PROGRAM) && config.contains(SERVE_ARG), "{config}");
        // The token reaches the server through the environment, never the arguments.
        assert!(!config.contains("nx_machine"), "{config}");
        assert_eq!(value(&tools.env, TOKEN_VAR), Some("nx_machine"));
        assert_eq!(value(&tools.env, URL_VAR), Some("https://api.nexus.test"));
    }

    #[test]
    fn codex_gets_it_with_the_fence_named_so_connector_writes_stay_the_leases() {
        let fence = [
            (nexus_client::fence::SESSION_VAR, "ses_1"),
            (nexus_client::fence::TOKEN_VAR, "7"),
        ];
        let tools = tools(SessionAgent::Codex, &[], &fence);
        assert_eq!(tools.names, ["nexus"]);
        let config = tools.args.join(" ");
        assert!(config.starts_with("-c mcp_servers.nexus="), "{config}");
        for name in [
            URL_VAR,
            TOKEN_VAR,
            nexus_client::fence::SESSION_VAR,
            nexus_client::fence::TOKEN_VAR,
        ] {
            assert!(config.contains(name), "{name} in {config}");
        }
        assert!(!config.contains("nx_machine"), "{config}");
        assert_eq!(value(&tools.env, nexus_client::fence::SESSION_VAR), Some("ses_1"));
    }

    #[test]
    fn a_nexus_server_in_mcp_json_wins() {
        assert_eq!(tools(SessionAgent::Claude, &["nexus"], &[]), CloudTools::default());
        assert_eq!(tools(SessionAgent::Codex, &["Nexus"], &[]), CloudTools::default());
        assert_eq!(tools(SessionAgent::Claude, &["github"], &[]).names, ["nexus"]);
    }

    #[test]
    fn an_agent_that_takes_session_servers_gets_the_skipped_servers_notice() {
        let tools = tools(SessionAgent::Opencode, &[], &[]);
        assert!(tools.args.is_empty() && tools.env.is_empty() && tools.names.is_empty());
        assert!(tools.session.servers.is_empty());
        assert!(tools.session.cloud_without_tools);
        assert!(tools.session.left_out.is_empty());
    }
}
