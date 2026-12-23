use super::*;

fn declared_name<'a>(frame: &'a Value, _: &[String]) -> Option<McpTool<'a>> {
    Some(McpTool {
        name: field(frame, "name")?.into(),
        input: None,
    })
}

fn present(call: ApprovalCall<'_>) -> ApprovalPresentation {
    let name = call
        .retained_tool
        .unwrap_or(if call.kind == "execute" { "Bash" } else { "Tool request" });
    ApprovalPresentation {
        name: name.into(),
        input: call.input.clone(),
        deny_only: false,
    }
}

fn fixture(opt_in: bool) -> Driver {
    let mut profile = ACP_PROFILE;
    profile.mcp_tool_name = Some(declared_name);
    profile.permission_presentation = opt_in.then_some(PermissionPresentation {
        identify: None,
        present,
    });
    let mut driver = Driver::new(&start(), profile);
    driver.session = Some(SESSION.into());
    driver
}

fn read_permission(driver: &mut dyn Protocol, call: &Value) -> Vec<WbEvent> {
    driver
        .read(
            &json!({"jsonrpc":"2.0","id":"approval","method":"session/request_permission",
                "params":{"sessionId":SESSION,"toolCall":call,"options":[]}})
            .to_string(),
        )
        .into_iter()
        .filter_map(|out| match out {
            Out::Event(event) => Some(event),
            _ => None,
        })
        .collect()
}

fn approval(events: &[WbEvent]) -> (&str, &Value, Option<&str>) {
    events
        .iter()
        .find_map(|event| match event {
            WbEvent::Approval {
                tool,
                input,
                description,
                ..
            } => Some((tool.as_str(), input, description.as_deref())),
            _ => None,
        })
        .expect("approval event")
}

#[test]
fn only_an_opted_in_profile_presents_full_raw_shell_arguments() {
    let raw = json!({"command":"make","args":["check"],"cwd":"/fixture"});
    let compact = json!({"command":"make"});
    for opt_in in [false, true] {
        let out = read_permission(
            &mut fixture(opt_in),
            &json!({"toolCallId":"test","kind":"execute","title":"Build","rawInput":raw}),
        );
        let expected = if opt_in { &raw } else { &compact };
        assert_eq!(approval(&out), ("Bash", expected, Some("Build")));
        assert!(out.iter().any(|event| matches!(event, WbEvent::Tool {name,input,..}
            if name == "Bash" && input == &compact)));
    }
}

#[test]
fn only_an_opted_in_profile_retains_the_identity_from_tool_updates() {
    for opt_in in [false, true] {
        let mut driver = fixture(opt_in);
        driver.tool(
            &json!({"toolCallId":"fixture","name":"mcp__example__lookup","kind":"other","title":"Report",
            "rawInput":{"query":"first"}}),
            false,
        );
        let input = json!({"query":"latest","limit":2});
        let out = read_permission(
            &mut driver,
            &json!({"toolCallId":"fixture","name":"mcp__example__details","rawInput":input}),
        );
        let (name, title) = if opt_in {
            ("mcp__example__lookup", Some("Report"))
        } else {
            ("mcp__example__details", None)
        };
        assert_eq!(approval(&out), (name, &input, title));
    }

    let out = read_permission(
        &mut fixture(true),
        &json!({"toolCallId":"fixture","name":"mcp__example__lookup","title":"Report","rawInput":{"query":"example"}}),
    );
    assert_eq!(
        approval(&out),
        ("Tool request", &json!({"query":"example"}), Some("Report"))
    );
}

#[test]
fn opted_in_approval_and_tool_events_use_main_app_action_masking() {
    let tool = "mcp__nexus_app__do_app_action";
    let action = crate::app_actions::mcp::ADD;
    for args in [
        json!({"definition":"example"}),
        json!({"headers":{"Authorization":"fixture-only-value"}}),
    ] {
        let raw = json!({"id":action,"args":args});
        let frame = json!({"toolCallId":"fixture","name":tool,"kind":"other","rawInput":raw});
        let mut main = read_permission(&mut fixture(false), &frame);
        for event in &mut main {
            crate::orchestra::redact_arguments(event);
        }
        let expected = json!({"id":action});
        assert_eq!(approval(&main), (tool, &expected, None));

        let mut driver = fixture(true);
        driver.profile.permission_presentation = Some(PermissionPresentation {
            identify: None,
            present: |call| ApprovalPresentation {
                name: "mcp__nexus_app__do_app_action".into(),
                input: call.input.clone(),
                deny_only: false,
            },
        });
        let shown = read_permission(&mut driver, &frame);
        assert_eq!(approval(&shown), approval(&main));
        assert!(shown.iter().any(|event| matches!(event, WbEvent::Tool {input,..}
            if input == &expected)));
    }
}

#[test]
fn the_live_protocol_wrapper_forwards_the_working_directory_to_the_approval_hook() {
    let mut driver = fixture(true);
    driver.profile.permission_presentation = Some(PermissionPresentation {
        identify: None,
        present: |call| {
            assert_eq!(call.working_directory, Some(Path::new("/work/actual")));
            ApprovalPresentation {
                name: "Tool request".into(),
                input: call.input.clone(),
                deny_only: false,
            }
        },
    });
    let mut protocol = crate::title::wrap(Box::new(driver), "fixture");
    protocol.agent_working_directory(Path::new("/work/actual"));
    let raw = json!({"command":"make","args":["check"],"cwd":"/work/actual"});
    let out = read_permission(
        protocol.as_mut(),
        &json!({"toolCallId":"fixture","kind":"execute","rawInput":raw}),
    );
    assert_eq!(approval(&out), ("Tool request", &raw, None));
    assert!(out.iter().any(|event| matches!(event, WbEvent::Tool {name,input,..}
        if name == "Bash" && input == &json!({"command":"make"}))));
}

#[test]
fn an_opted_in_profile_can_resolve_an_approval_against_the_mounted_servers() {
    let mut driver = fixture(true);
    driver.profile.permission_presentation = Some(PermissionPresentation {
        identify: Some(|frame, mcp| {
            (frame["title"] == "fixture-inspect" && mcp.names().iter().any(|name| name == "fixture"))
                .then(|| "mcp__fixture__inspect".into())
        }),
        present: |call| ApprovalPresentation {
            name: call.identified_tool.unwrap_or("Tool request").into(),
            input: call.input.clone(),
            deny_only: false,
        },
    });
    for (id, mounted) in [("unmounted", false), ("mounted", true)] {
        driver.session_mcp(SessionMcp {
            servers: if mounted {
                vec![json!({"name":"fixture"})]
            } else {
                Vec::new()
            },
            ..SessionMcp::default()
        });
        let input = json!({"file":"README.md","options":{"limit":2}});
        let result = read_permission(
            &mut driver,
            &json!({"toolCallId":id,"title":"fixture-inspect","kind":"other","rawInput":input}),
        );
        let expected = if mounted {
            "mcp__fixture__inspect"
        } else {
            "Tool request"
        };
        assert_eq!(approval(&result), (expected, &input, Some("fixture-inspect")));
    }
}
