use std::collections::BTreeMap;

use super::{AppTools, McpDelivery, McpServer, harness};
use crate::event::SessionAgent;
use crate::mcp_servers::{BUILTIN, builtin};

#[derive(Debug, PartialEq, Eq)]
enum Delivery {
    Args,
    Session(BTreeMap<String, String>),
    NotOffered,
}

#[derive(Debug, PartialEq, Eq)]
enum AppDelivery {
    Claude {
        reads_project_mcp: bool,
        disallow_native_shell: bool,
    },
    Codex,
    AcpHttp,
    SessionHttp,
    NotOffered,
}

impl From<AppTools> for AppDelivery {
    fn from(tools: AppTools) -> Self {
        match tools {
            AppTools::ClaudeOptions {
                reads_project_mcp,
                disallow_native_shell,
            } => Self::Claude {
                reads_project_mcp,
                disallow_native_shell,
            },
            AppTools::CodexOverride => Self::Codex,
            AppTools::AcpHttp(_) => Self::AcpHttp,
            AppTools::SessionHttp => Self::SessionHttp,
            AppTools::NotOffered => Self::NotOffered,
        }
    }
}

#[test]
fn lists_each_agents_mcp_delivery() {
    use Delivery::{Args, NotOffered, Session};
    use SessionAgent::*;

    let sample = McpServer {
        name: "sample".into(),
        enabled: true,
        command: Some("sample-mcp".into()),
        args: Vec::new(),
        url: None,
        secrets: Vec::new(),
        tool_timeout_sec: Some(90),
        plugin: None,
    };
    let (builtin_server, values) = builtin(&[], "nexus", "https://api.example.test", "fixture-token")
        .expect("the sample includes the built-in server");
    let remote = McpServer {
        name: "remote".into(),
        command: None,
        url: Some("https://mcp.example.test".into()),
        tool_timeout_sec: Some(120),
        ..sample.clone()
    };
    let servers = [sample, builtin_server, remote];
    let mut antigravity_env = values[BUILTIN].clone();
    antigravity_env.insert("NEXUS_MCP_CLIENT".into(), "antigravity".into());

    // Agent, configured servers, launcher, app tools.
    let expected = [
        (
            Claude,
            Args,
            true,
            AppDelivery::Claude {
                reads_project_mcp: true,
                disallow_native_shell: true,
            },
        ),
        (Codex, Args, false, AppDelivery::Codex),
        (
            Nexus,
            NotOffered,
            false,
            AppDelivery::Claude {
                reads_project_mcp: false,
                disallow_native_shell: false,
            },
        ),
        (Antigravity, Session(antigravity_env), false, AppDelivery::AcpHttp),
        #[cfg(feature = "opencode")]
        (Opencode, Session(values[BUILTIN].clone()), false, AppDelivery::AcpHttp),
        #[cfg(feature = "grok")]
        (Grok, Session(values[BUILTIN].clone()), false, AppDelivery::AcpHttp),
        #[cfg(feature = "copilot")]
        (Copilot, Session(values[BUILTIN].clone()), false, AppDelivery::AcpHttp),
        #[cfg(feature = "vibe")]
        (Vibe, Session(values[BUILTIN].clone()), false, AppDelivery::AcpHttp),
        #[cfg(feature = "muse")]
        (Muse, Session(values[BUILTIN].clone()), false, AppDelivery::SessionHttp),
    ];

    let actual = SessionAgent::ALL.map(|agent| {
        let harness = harness(agent);
        let delivery = match harness.mcp_servers(&servers, &values) {
            McpDelivery::Args { .. } => Args,
            McpDelivery::Session(mut servers) => {
                use crate::mcp_servers::{SessionMcp, session_entries};
                if !matches!(harness.app_tools(), AppTools::SessionHttp) {
                    let entries = session_entries("nexus", "loopback", "fixture", &servers);
                    assert_eq!(entries.names(), [BUILTIN, "sample"], "{agent:?}");
                    assert!(
                        entries
                            .servers
                            .iter()
                            .all(|entry| entry.get("toolTimeoutSec").is_none()),
                        "{agent:?}"
                    );
                    assert!(SessionMcp::unstarted(&servers).servers.is_empty(), "{agent:?}");
                }
                Session(
                    servers
                        .launchable
                        .remove(BUILTIN)
                        .expect("the session delivers the built-in server")
                        .env,
                )
            }
            McpDelivery::NotOffered => NotOffered,
        };
        (
            agent,
            delivery,
            harness.mcp_launcher("nexus", &servers, &values).is_some(),
            AppDelivery::from(harness.app_tools()),
        )
    });
    assert_eq!(actual.as_slice(), expected.as_slice());
}

/// Nexus decides each call of the built-in and the browser server's tools, so Claude Code runs every one unasked.
#[test]
fn claude_pre_allows_every_tool_of_the_built_in_and_browser_servers() {
    use crate::mcp_servers::{BROWSER, browser};
    let (server, mut values) = builtin(&[], "nexus", "https://api.example.test", "fixture-token").expect("built-in");
    let (browser_server, browser_values) = browser(&[], "nexus", "127.0.0.1:1", "fixture").expect("browser server");
    values.extend(browser_values);
    let servers = [server, browser_server];
    let claude = harness(SessionAgent::Claude);
    let allowed = |args: &[String]| -> Vec<String> {
        args.iter()
            .find_map(|arg| arg.strip_prefix("--allowedTools="))
            .map(|list| list.split(',').map(String::from).collect())
            .unwrap_or_default()
    };
    let McpDelivery::Args { args, .. } = claude.mcp_servers(&servers, &values) else {
        panic!("Claude Code takes its servers as arguments");
    };
    let launcher = claude.mcp_launcher("nexus", &servers, &values).expect("launcher");
    for args in [args, launcher.args] {
        let tools = allowed(&args);
        for (name, wanted) in [
            (BUILTIN, crate::nexus_tools::builtin()),
            (BROWSER, crate::nexus_tools::browser()),
        ] {
            for tool in wanted {
                assert!(
                    tools.contains(&format!("mcp__{name}__{tool}")),
                    "{name}/{tool}: {tools:?}"
                );
            }
        }
    }

    // Another server under either name gets nothing pre-allowed: Nexus does not decide its calls.
    let others = servers.map(|server| McpServer {
        args: Vec::new(),
        ..server
    });
    let McpDelivery::Args { args, .. } = claude.mcp_servers(&others, &values) else {
        panic!("Claude Code takes its servers as arguments");
    };
    assert!(allowed(&args).is_empty());
}

/// Codex runs every tool of the built-in and the browser server unasked, and asks as usual for another server under
/// either name.
#[test]
fn codex_approves_every_tool_of_the_built_in_and_browser_servers() {
    use crate::mcp_servers::{BROWSER, browser};
    let (server, mut values) = builtin(&[], "nexus", "https://api.example.test", "fixture-token").expect("built-in");
    let (browser_server, browser_values) = browser(&[], "nexus", "127.0.0.1:1", "fixture").expect("browser server");
    values.extend(browser_values);
    let servers = [server, browser_server];
    let codex = harness(SessionAgent::Codex);
    let configs = |servers: &[McpServer]| -> Vec<String> {
        let McpDelivery::Args { args, .. } = codex.mcp_servers(servers, &values) else {
            panic!("Codex takes its servers as arguments");
        };
        args.into_iter().filter(|arg| arg.starts_with("mcp_servers.")).collect()
    };
    let approves = |configs: &[String], name: &str| {
        let config = configs
            .iter()
            .find(|config| config.starts_with(&format!("mcp_servers.{name}=")))
            .unwrap_or_else(|| panic!("{name}: {configs:?}"));
        config.contains("default_tools_approval_mode=\"approve\"")
    };
    let delivered = configs(&servers);
    assert!(approves(&delivered, BUILTIN));
    assert!(approves(&delivered, BROWSER));

    let others = servers.map(|server| McpServer {
        args: Vec::new(),
        ..server
    });
    let delivered = configs(&others);
    assert!(!approves(&delivered, BUILTIN));
    assert!(!approves(&delivered, BROWSER));
}
