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
        assert_eq!(approval, Some(("Build information", &input)));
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
    let input = json!({"CommandLine":"printf", "args":["%s","fixture"],"cwd":"/fixture/other"});
    assert_shell_approval(&input, &input);
}

#[test]
fn shell_approvals_use_the_title_when_the_input_is_empty() {
    assert_shell_approval(&json!({}), &json!({"command":"printf fixture"}));
}

fn assert_shell_approval(raw: &Value, expected: &Value) {
    let mut driver = Driver::new(&start(), crate::harness::antigravity::ACP_PROFILE);
    driver.session = Some(SESSION.into());
    let out = driver.read(
        &json!({
            "jsonrpc":"2.0","method":"session/request_permission","id":"fixture",
            "params":{"sessionId":SESSION,"options":[],"toolCall":{
                "toolCallId":"fixture","kind":"execute","title":"printf fixture","rawInput":raw
            }}
        })
        .to_string(),
    );
    assert!(out.iter().any(
        |event| matches!(event, Out::Event(WbEvent::Tool {name,input,..}) if name == "Bash" && input == expected)
    ));
    assert!(out.iter().any(
        |event| matches!(event, Out::Event(WbEvent::Approval {tool,input,..}) if tool == "Bash" && input == expected)
    ));
}
