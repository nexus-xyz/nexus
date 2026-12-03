use super::*;
use crate::event::SessionAgent;
use crate::mcp_servers::{self, APP_ADDRESS_VAR, APP_TOKEN_VAR, BROWSER, BROWSER_TOKEN_VAR, BUILTIN, TOKEN_VAR};

#[test]
fn the_profile_says_what_grok_accepts_and_offers_a_level() {
    let levels = ACP_PROFILE.levels.expect("levels");
    assert_eq!(
        levels.unsupported,
        "Grok thinks at low, medium, high or extra high, as its model lists them."
    );
    assert!(nexus_agents::Grok.session_features().effort_selection);
}

#[test]
fn grok_delivers_local_servers_through_the_session_launcher() {
    let db = McpServer {
        name: "db".into(),
        enabled: true,
        command: Some("db-mcp".into()),
        args: vec!["--local".into()],
        url: None,
        secrets: vec!["DB_TOKEN".into()],
        tool_timeout_sec: None,
        plugin: None,
    };
    let remote = McpServer {
        name: "docs".into(),
        command: None,
        url: Some("https://docs.example.test/mcp".into()),
        ..db.clone()
    };
    let off = McpServer {
        name: "off".into(),
        enabled: false,
        ..db.clone()
    };
    let program = "/opt/nexus";
    let address = "127.0.0.1:4123";
    let (builtin, mut values) =
        mcp_servers::builtin(&[], program, "https://api.example.test", "gateway-fixture").expect("built-in");
    let (browser, browser_values) = mcp_servers::browser(&[], program, address, "browser-fixture").expect("browser");
    values.extend(browser_values);
    values.insert("db".into(), [("DB_TOKEN".into(), "db-fixture".into())].into());
    let servers = [db, remote, off, builtin, browser];

    assert!(mcp_servers::in_session(SessionAgent::Grok));
    assert!(
        !Grok.app_tools().offered(),
        "Grok uses its own shell instead of the shared terminal"
    );
    assert_eq!(
        mcp_servers::launch(SessionAgent::Grok, &servers, &values),
        (vec![], vec![])
    );
    assert!(Grok.mcp_launcher(program, &servers, &values).is_none());
    let session = mcp_servers::session(SessionAgent::Grok, &servers, &values).expect("session delivery");
    assert_eq!(session.launchable["db"].command, "db-mcp");
    assert_eq!(session.launchable["db"].args, ["--local"]);
    assert_eq!(session.launchable["db"].env["DB_TOKEN"], "db-fixture");
    assert_eq!(session.launchable[BUILTIN].env[TOKEN_VAR], "gateway-fixture");
    assert!(!session.launchable[BUILTIN].env.contains_key(mcp_servers::CLIENT_VAR));
    assert_eq!(session.launchable[BROWSER].env[BROWSER_TOKEN_VAR], "browser-fixture");

    let entries = mcp_servers::session_entries(program, address, "launch-fixture", &session);
    assert_eq!(entries.remote, ["docs"]);
    assert!(entries.left_out.is_empty());
    assert_eq!(
        entries.servers,
        ["db", BUILTIN, BROWSER].map(|name| json!({
            "name": name, "command": program, "args": [mcp_servers::launch_arg(name)], "env": [
                {"name": APP_ADDRESS_VAR, "value": address},
                {"name": APP_TOKEN_VAR, "value": "launch-fixture"},
            ],
        })),
    );
}

#[test]
fn grok_qualifies_tools_from_launched_servers() {
    let servers = [
        "nexus".into(),
        "nexus__pages".into(),
        "nexus_browser".into(),
        "db".into(),
    ];
    let name = |update| mcp::tool_name(&update, &servers).map(|tool| tool.name);
    for (update, expected) in [
        (
            json!({"rawInput":{"tool_name":"nexus__createPage"}, "title":"db__status"}),
            "mcp__nexus__createPage",
        ),
        (
            json!({"rawInput":{"tool_name":""}, "kind":"other", "title":"nexus__createPage"}),
            "mcp__nexus__createPage",
        ),
        (
            json!({"kind":"other", "title":"db__migrate --dry-run", "name":"nexus_browser__browser_open"}),
            "mcp__nexus_browser__browser_open",
        ),
        (
            json!({"title":"use_tool", "name":"", "rawOutput":{"type":"MCP","server_name":"playwright","tool_name":"navigate"}}),
            "mcp__playwright__navigate",
        ),
        (
            json!({"title":"use_tool", "rawInput":{"tool_name":"playwright__navigate"}, "_meta":{"x.ai/tool":{"name":"use_tool"}}}),
            "mcp__playwright__navigate",
        ),
    ] {
        assert_eq!(name(update).as_deref(), Some(expected));
    }
    for name in [
        "unconfigured__browser_open",
        "nexus_browser__playwright__navigate",
        "nexus__pages__create",
        "db__migrate --dry-run",
        "db__migrate/path",
        "use_tool",
        "nexus__",
        "mcp__nexus__createPage",
    ] {
        assert!(
            mcp::tool_name(&json!({"kind":"other","title":name}), &servers).is_none(),
            "{name}"
        );
    }
    assert_eq!(name(json!({"title":"db__migrate"})), None);
    assert_eq!(name(json!({"kind":"execute", "title":"db__migrate"})), None);
    assert_eq!(
        name(json!({"rawOutput":{"type":"MCP","server_name":"nexus__pages","tool_name":"create"}})),
        None
    );
    assert_eq!(
        name(json!({"rawOutput":{"type":"Shell","server_name":"db","tool_name":"migrate"}})),
        None
    );
}

#[test]
fn grok_passes_through_mcp_text_without_a_structured_part() {
    let pretty = serde_json::to_string_pretty(&json!({"page":{"id":"pag_draft","title":"Draft"}})).expect("page");
    for text in ["pong", pretty.as_str()] {
        let raw = json!({"type":"MCP","tool_name":"createPage","server_name":"nexus","output":{"OkayOutput":text}});
        assert_eq!(mcp::tool_output(&raw), Some(text));
    }
}
