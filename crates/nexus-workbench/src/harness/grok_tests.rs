use super::*;
use crate::event::SessionAgent;
use crate::mcp_servers::{self, APP_ADDRESS_VAR, APP_TOKEN_VAR, BROWSER, BROWSER_TOKEN_VAR, BUILTIN, TOKEN_VAR};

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
    assert_eq!(session.launchable[BROWSER].env[BROWSER_TOKEN_VAR], "browser-fixture");

    let entries = mcp_servers::session_entries(program, address, "launch-fixture", &session);
    assert_eq!(entries.skipped, ["docs"]);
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
fn grok_gets_session_tool_guidance_and_uses_its_native_shell() {
    assert!(matches!(Grok.instructions(), Instructions::SessionTools));
    assert!(!Grok.app_tools().offered());
}

#[test]
fn grok_qualifies_tools_from_launched_servers() {
    let servers = ["nexus".into(), "nexus_browser".into()];
    assert_eq!(
        mcp_tool_name("nexus__createPage", &servers).as_deref(),
        Some("mcp__nexus__createPage")
    );
    assert_eq!(
        mcp_tool_name("nexus_browser__browser_open", &servers).as_deref(),
        Some("mcp__nexus_browser__browser_open"),
    );
    for name in [
        "unconfigured__browser_open",
        "use_tool",
        "nexus__",
        "mcp__nexus__createPage",
    ] {
        assert_eq!(mcp_tool_name(name, &servers), None);
    }
}
