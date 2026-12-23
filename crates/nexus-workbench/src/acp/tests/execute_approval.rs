use super::*;

fn structured_execute_approval(profile: Profile) {
    let mut driver = Driver::new(&start(), profile);
    driver.session = Some(SESSION.into());
    let input = json!({"cwd":"/work/fixture","arguments":["--version"]});
    for kind_in_ask in [true, false] {
        let id = format!("call-{kind_in_ask}");
        let mut call = json!({"toolCallId":id,"title":"Build information","kind":"execute","rawInput":input});
        let mut update = call.clone();
        update["sessionUpdate"] = json!("tool_call");
        driver.read(
            &json!({
                "jsonrpc":"2.0","method":"session/update","params":{"sessionId":SESSION,"update":update}
            })
            .to_string(),
        );
        if !kind_in_ask {
            call.as_object_mut().expect("tool call").remove("kind");
        }
        let out = driver.read(
            &json!({
                "jsonrpc":"2.0","method":"session/request_permission","id":id,
                "params":{"sessionId":SESSION,"toolCall":call,"options":[]}
            })
            .to_string(),
        );
        let approval = out.iter().find_map(|out| match out {
            Out::Event(WbEvent::Approval { tool, input, .. }) => Some((tool.as_str(), input)),
            _ => None,
        });
        assert_eq!(approval, Some(("Bash", &input)));
    }
}

#[test]
fn antigravity_preserves_structured_execute_input() {
    structured_execute_approval(crate::harness::antigravity::ACP_PROFILE);
}

#[cfg(feature = "grok")]
#[test]
fn grok_preserves_structured_execute_input() {
    structured_execute_approval(crate::harness::grok::ACP_PROFILE);
}

#[cfg(feature = "opencode")]
#[test]
fn opencode_preserves_structured_execute_input() {
    structured_execute_approval(crate::harness::opencode::ACP_PROFILE);
}

#[test]
fn shell_approvals_keep_the_command_arguments_and_folder() {
    let expected = json!({"command":"printf", "args":["%s","fixture"],"cwd":"/fixture/other"});
    for key in ["CommandLine", "Command", "cmd"] {
        let input = json!({key:"printf", "args":["%s","fixture"],"cwd":"/fixture/other"});
        assert_shell_approval(&input, &expected);
    }
    assert_shell_approval(
        &json!({"command":"printf","CommandLine":"printf","args":["fixture"]}),
        &json!({"command":"printf","args":["fixture"]}),
    );
}

#[test]
fn shell_approvals_preserve_conflicting_command_fields() {
    let input = json!({"command":"printf fixture","CommandLine":"printf alternative"});
    assert_shell_approval(&input, &input);
}

#[test]
fn shell_approvals_keep_the_title_out_of_the_command_input() {
    for raw in [Value::Null, json!({}), json!(""), json!("  \n")] {
        let mut driver = Driver::new(&start(), crate::harness::antigravity::ACP_PROFILE);
        driver.session = Some(SESSION.into());
        let out = execute_ask(&mut driver, "Build", &raw);
        assert!(out.iter().any(
            |event| matches!(event, Out::Event(WbEvent::Approval {tool,input,description:Some(title),..})
                if tool == "Bash" && input == &json!({}) && title == "Build")
        ));
        assert!(
            out.iter()
                .any(|event| matches!(event, Out::Event(WbEvent::Tool {name,input,..})
                if name == "Bash" && input == &json!({"description":"Build"})))
        );
    }
}

#[test]
fn shell_approvals_normalize_string_input() {
    assert_shell_approval(&json!("make check"), &json!({"command":"make check"}));
}

#[test]
fn an_empty_update_without_a_kind_keeps_known_input() {
    let mut driver = Driver::new(&start(), crate::harness::antigravity::ACP_PROFILE);
    driver.session = Some(SESSION.into());
    let raw = json!({"command":"make","args":["check"]});
    for (notice, input) in [("tool_call", raw.clone()), ("tool_call_update", json!({}))] {
        send_execute_update(
            &mut driver,
            json!({"sessionUpdate":notice,"toolCallId":"fixture",
            "title":"Build","rawInput":input}),
        );
    }
    let out = execute_ask(&mut driver, "Build", &Value::Null);
    assert!(
        out.iter()
            .any(|event| matches!(event, Out::Event(WbEvent::Approval {tool,input,..})
            if tool == "Bash" && input == &raw))
    );
}

fn send_execute_update(driver: &mut Driver, update: Value) {
    driver.read(
        &json!({"jsonrpc":"2.0","method":"session/update",
        "params":{"sessionId":SESSION,"update":update}})
        .to_string(),
    );
}

#[test]
fn an_explicit_command_and_an_earlier_mcp_call_show_both_reports() {
    let earlier = json!({"ServerName":"fixture","ToolName":"lookup","Arguments":{"query":"first"}});
    let raw = json!({"command":"make","args":["check"]});
    let mut driver = Driver::new(&start(), crate::harness::antigravity::ACP_PROFILE);
    driver.session = Some(SESSION.into());
    send_execute_update(
        &mut driver,
        json!({"sessionUpdate":"tool_call","toolCallId":"fixture",
        "title":"Lookup","kind":"other","name":"call_mcp_tool","rawInput":earlier}),
    );
    let out = execute_ask(&mut driver, "Build", &raw);
    let expected = json!({"command":"make","reportedInputs":[earlier,raw],"currentReport":2});
    assert!(
        out.iter()
            .any(|event| matches!(event, Out::Event(WbEvent::Approval {tool,input,..})
            if tool == "Bash" && input == &expected))
    );
}

#[test]
fn antigravity_execute_keeps_a_confirmed_mcp_identity() {
    let raw = json!({"ServerName":"fixture","ToolName":"lookup","Arguments":{"query":"first"}});
    let mut driver = Driver::new(&start(), crate::harness::antigravity::ACP_PROFILE);
    driver.session = Some(SESSION.into());
    send_execute_update(
        &mut driver,
        json!({"sessionUpdate":"tool_call","toolCallId":"fixture",
        "kind":"execute","name":"call_mcp_tool","rawInput":raw}),
    );
    let out = execute_ask(&mut driver, "Lookup", &raw);
    assert!(
        out.iter()
            .any(|event| matches!(event, Out::Event(WbEvent::Approval {tool,input,..})
            if tool == "mcp__fixture__lookup" && input == &raw["Arguments"]))
    );
}

#[cfg(feature = "grok")]
#[test]
fn grok_lookup_keeps_its_normal_mcp_approval() {
    let raw = json!({"variant":"UseTool","tool_name":"fixture__lookup","tool_input":{"query":"first"}});
    let mut driver = Driver::new(&start(), crate::harness::grok::ACP_PROFILE);
    driver.session = Some(SESSION.into());
    send_execute_update(
        &mut driver,
        json!({"sessionUpdate":"tool_call","toolCallId":"fixture",
        "kind":"other","title":"Lookup","rawInput":raw}),
    );
    let out = driver.read(
        &json!({"jsonrpc":"2.0","method":"session/request_permission","id":"fixture",
        "params":{"sessionId":SESSION,"toolCall":{"toolCallId":"fixture","kind":"other","title":"Lookup",
        "rawInput":raw},"options":[]}})
        .to_string(),
    );
    assert!(
        out.iter()
            .any(|event| matches!(event, Out::Event(WbEvent::Approval {tool,input,..})
            if tool == "mcp__fixture__lookup" && input == &raw["tool_input"]))
    );
}

fn assert_shell_approval(raw: &Value, expected: &Value) {
    let mut driver = Driver::new(&start(), crate::harness::antigravity::ACP_PROFILE);
    driver.session = Some(SESSION.into());
    let out = execute_ask(&mut driver, "printf fixture", raw);
    assert!(out.iter().any(
        |event| matches!(event, Out::Event(WbEvent::Tool {name,input,..}) if name == "Bash" && input == expected)
    ));
    assert!(out.iter().any(
        |event| matches!(event, Out::Event(WbEvent::Approval {tool,input,..}) if tool == "Bash" && input == expected)
    ));
}

fn execute_ask(driver: &mut Driver, title: &str, raw: &Value) -> Vec<Out> {
    driver.read(
        &json!({
            "jsonrpc":"2.0","method":"session/request_permission","id":"fixture",
            "params":{"sessionId":SESSION,"options":[],"toolCall":{
                "toolCallId":"fixture","kind":"execute","title":title,"rawInput":raw
            }}
        })
        .to_string(),
    )
}

#[test]
fn execute_titles_stay_on_command_cards() {
    let input = json!({"args":["--version"]});
    for title in ["AskUserQuestion", "ExitPlanMode", "mcp__nexus_app__do_app_action"] {
        let mut driver = Driver::new(&start(), crate::harness::antigravity::ACP_PROFILE);
        driver.session = Some(SESSION.into());
        let out = execute_ask(&mut driver, title, &input);
        assert!(out.iter().any(
            |out| matches!(out, Out::Event(WbEvent::Approval {tool,input:actual,description:Some(text),..})
                if tool == "Bash" && actual == &input && text == title)
        ));
    }
}

#[test]
fn execute_approvals_reconcile_input_across_frames() {
    let original = json!({"command":"make","args":["check"],"cwd":"/work/fixture"});
    let alternative = json!({"command":"just","args":["check"]});
    for (ask, expected) in [
        (Value::Null, original.clone()),
        (json!({}), original.clone()),
        (
            json!({"args":["test"]}),
            json!({"reportedInputs":[original,{"args":["test"]}],"currentReport":2}),
        ),
        (
            alternative.clone(),
            json!({"command":"just","reportedInputs":[original,alternative],"currentReport":2}),
        ),
        (
            json!("just check"),
            json!({"command":"just check","reportedInputs":[original,{"command":"just check"}],"currentReport":2}),
        ),
    ] {
        let mut driver = Driver::new(&start(), crate::harness::antigravity::ACP_PROFILE);
        driver.session = Some(SESSION.into());
        driver.read(
            &json!({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":SESSION,"update":{
                "sessionUpdate":"tool_call","toolCallId":"fixture","title":"Build","kind":"execute","rawInput":original
            }}})
            .to_string(),
        );
        let out = execute_ask(&mut driver, "Build", &ask);
        assert!(out.iter().any(
            |event| matches!(event, Out::Event(WbEvent::Approval {tool,input,..}) if tool == "Bash" && input == &expected)
        ), "{ask}");
    }
}

#[test]
fn a_second_command_report_that_drops_execution_fields_shows_both_reports() {
    for field in ["args", "sandbox_permissions", "env", "fixture_flag"] {
        let mut driver = Driver::new(&start(), crate::harness::antigravity::ACP_PROFILE);
        driver.session = Some(SESSION.into());
        let first = json!({"command":"make", field:"fixture"});
        let latest = json!({"command":"make"});
        send_execute_update(
            &mut driver,
            json!({"sessionUpdate":"tool_call","toolCallId":"fixture",
            "kind":"execute","rawInput":first}),
        );
        let out = execute_ask(&mut driver, "Build", &latest);
        let expected = json!({"command":"make","reportedInputs":[first,latest],"currentReport":2});
        assert!(out.iter().any(
            |event| matches!(event, Out::Event(WbEvent::Approval {tool,input,..}) if tool == "Bash" && input == &expected)
        ), "{field}");
    }
}

#[test]
fn reports_can_add_execution_fields_and_drop_display_context_without_a_conflict() {
    let mut driver = Driver::new(&start(), crate::harness::antigravity::ACP_PROFILE);
    driver.session = Some(SESSION.into());
    send_execute_update(
        &mut driver,
        json!({"sessionUpdate":"tool_call","toolCallId":"fixture",
        "kind":"execute","rawInput":{"command":"make","description":"Build fixture","timeout":1000}}),
    );
    let out = execute_ask(&mut driver, "Build", &json!({"command":"make","args":["check"]}));
    let expected = json!({"command":"make","args":["check"]});
    assert!(out.iter().any(
        |event| matches!(event, Out::Event(WbEvent::Approval {tool,input,..}) if tool == "Bash" && input == &expected)
    ));
}

#[test]
fn an_explicit_command_takes_precedence_over_a_retained_wrapper() {
    let mut driver = Driver::new(&start(), crate::harness::antigravity::ACP_PROFILE);
    driver.session = Some(SESSION.into());
    let lookup = json!({"ServerName":"fixture","ToolName":"lookup","Arguments":{"query":"fixture"}});
    let partial = json!({"Arguments":{"query":"check"}});
    for (stage, input) in [("tool_call", &lookup), ("tool_call_update", &partial)] {
        send_execute_update(
            &mut driver,
            json!({"sessionUpdate":stage,"toolCallId":"fixture","kind":"execute","name":"call_mcp_tool","rawInput":input}),
        );
    }
    let raw = json!({"CommandLine":"make","Arguments":["check"]});
    let output = execute_ask(&mut driver, "Build", &raw);
    let expected = json!({"command":"make","reportedInputs":[lookup,partial,{"command":"make","Arguments":["check"]}],"currentReport":3});
    assert!(
        output
            .iter()
            .any(|out| matches!(out, Out::Event(WbEvent::Approval { tool, input, .. })
            if tool == "Bash" && input == &expected))
    );
}

#[test]
fn execute_reports_are_kept_until_a_later_report_contains_them() {
    let command = json!({"command":"make"});
    let full = json!({"command":"make","args":["check"]});
    let sandbox = json!({"command":"make","args":["check"],"sandbox_permissions":"use_default"});
    let changed = json!({"command":"make","args":["test"]});
    let contextual = json!({"command":"make","args":["check"],"description":"Run checks","timeout":5000});
    let empty = json!({});
    let input_only = json!({"args":["check"]});
    let cases: &[(&str, &[&Value], &[usize])] = &[
        ("same", &[&full, &full], &[1]),
        ("added field", &[&command, &full], &[1]),
        ("dropped field", &[&full, &command], &[0, 1]),
        ("changed field", &[&full, &changed], &[0, 1]),
        ("empty report without kind", &[&full, &empty], &[0]),
        ("context omitted", &[&contextual, &full], &[1]),
        (
            "three reports drop execution settings",
            &[&sandbox, &full, &command],
            &[0, 1, 2],
        ),
        ("later report covers both", &[&command, &input_only, &full], &[2]),
        (
            "only the closest conflicting report is superseded",
            &[&changed, &command, &full],
            &[0, 2],
        ),
    ];
    for (case, reports, kept) in cases {
        let mut driver = Driver::new(&start(), crate::harness::antigravity::ACP_PROFILE);
        driver.session = Some(SESSION.into());
        for (index, input) in reports.iter().enumerate() {
            let mut update = json!({"sessionUpdate":if index == 0 {"tool_call"} else {"tool_call_update"},
                "toolCallId":"fixture","rawInput":input});
            if !input.as_object().is_some_and(serde_json::Map::is_empty) {
                update["kind"] = json!("execute");
            }
            send_execute_update(&mut driver, update);
        }
        let out = execute_ask(&mut driver, "Build", &Value::Null);
        let actual = out
            .iter()
            .find_map(|out| match out {
                Out::Event(WbEvent::Approval { tool, input, .. }) if tool == "Bash" => Some(input),
                _ => None,
            })
            .expect("command approval");
        let expected: Vec<&Value> = kept.iter().map(|index| reports[*index]).collect();
        if let [only] = expected.as_slice() {
            assert_eq!(actual, *only, "{case}");
        } else {
            assert_eq!(actual["reportedInputs"], json!(expected), "{case}");
            assert_eq!(actual["currentReport"], expected.len(), "{case}");
        }
    }
}

#[test]
fn synthetic_antigravity_shell_call_keeps_reports_that_arrive_before_its_kind() {
    let mut driver = Driver::new(&start(), crate::harness::antigravity::ACP_PROFILE);
    driver.session = Some(SESSION.into());
    let arguments = json!({"Arguments":["check"]});
    let folder = json!({"cwd":"/work"});
    for (status, input) in [("tool_call", &arguments), ("tool_call_update", &folder)] {
        send_execute_update(
            &mut driver,
            json!({"sessionUpdate":status,"toolCallId":"fixture","rawInput":input}),
        );
    }
    let out = execute_ask(&mut driver, "Build", &json!({"CommandLine":"make"}));
    let expected = json!({
        "command":"make","currentReport":3,"reportedInputs":[arguments, folder, {"command":"make"}]
    });
    assert!(
        out.iter()
            .any(|out| matches!(out, Out::Event(WbEvent::Approval { tool, input, .. })
            if tool == "Bash" && input == &expected))
    );
}
