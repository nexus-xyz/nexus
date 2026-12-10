use super::*;

#[test]
fn antigravity_checks_the_live_version_without_an_http_advertisement() {
    for (version, offered) in [("1.5.23", false), ("1.5.24", true)] {
        let mut driver = antigravity(&start());
        driver.session_mcp(SessionMcp {
            servers: vec![json!({"name": crate::orchestra::SERVER, "type": "http"})],
            app_servers: crate::mcp_servers::AppServers {
                tool_access: crate::orchestra::AppToolAccess::SubsessionsOnly,
                session_tools: Some(crate::orchestra::Toolsets {
                    crew: true,
                    report: true,
                    ..Default::default()
                }),
                ..Default::default()
            },
            ..Default::default()
        });
        let initialize = sent(&driver.open())[0]["id"].clone();
        let out = driver.read(
            &json!({"jsonrpc":"2.0","id":initialize,"result":{"protocolVersion":1,"agentInfo":{"version":version}}})
                .to_string(),
        );
        assert_eq!(methods(&out), ["session/new"]);
        assert_eq!(out.contains(&Out::AppToolsUnavailable), !offered);
        let open = &sent(&out)[0]["params"];
        assert_eq!(
            open["mcpServers"].as_array().expect("MCP servers").len(),
            usize::from(offered)
        );
        let append = open["_meta"]["antigravity"]["systemPrompt"]["append"]
            .as_str()
            .expect("Antigravity system prompt");
        assert!(append.contains("viewer link"));
        for hint in ["Call list_projects", "report_to_parent"] {
            assert_eq!(append.contains(hint), offered, "{version}: {hint}");
        }
        assert!(append.contains("run_command"));
        assert!(!append.contains("terminal_"));
    }
}
