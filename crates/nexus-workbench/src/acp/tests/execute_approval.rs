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
