use super::*;

#[test]
fn existing_profiles_keep_their_mode_requests_and_usage() {
    for (profile, opening_mode, live_mode) in [
        (crate::harness::grok::ACP_PROFILE, Some("ask"), Some("plan")),
        (crate::harness::opencode::ACP_PROFILE, Some("build"), Some("plan")),
        (ACP_PROFILE, Some("default"), Some("plan")),
        (Profile::generic("Custom agent".into()), None, None),
    ] {
        let mut driver = Driver::new(&start(), profile);
        let initialize = sent(&driver.open()).remove(0);
        assert_eq!(initialize["method"], "initialize");
        let open = sent(&reply(
            &mut driver,
            &initialize,
            json!({"protocolVersion":1, "authMethods":[{"id":"grok.com"}]}),
        ))
        .remove(0);
        assert_eq!(open["method"], "session/new");

        assert!(
            driver
                .say(Say::User {
                    text: "one".into(),
                    images: vec![]
                })
                .is_empty()
        );
        let opened = reply(
            &mut driver,
            &open,
            json!({"sessionId": SESSION, "modes": {"currentModeId":"plan"}}),
        );
        let prompt = match opening_mode {
            Some(mode) => {
                assert_eq!(methods(&opened), ["session/set_mode"]);
                let set = sent(&opened).remove(0);
                assert_eq!(set["params"], json!({"sessionId": SESSION, "modeId": mode}));
                reply(&mut driver, &set, json!({}))
            }
            None => opened,
        };
        assert_eq!(methods(&prompt), ["session/prompt"]);
        assert!(
            driver
                .read(
                    &json!({
                        "jsonrpc":"2.0","method":"session/update","params":{"sessionId":SESSION,"update":{
                            "sessionUpdate":"usage_update","used":40,"size":120,
                        }}
                    })
                    .to_string()
                )
                .is_empty()
        );
        let turn = reply(
            &mut driver,
            &sent(&prompt)[0],
            json!({"stopReason":"end_turn", "usage":{"inputTokens":90,"outputTokens":10,"cachedReadTokens":30}}),
        );
        let window = opening_mode.map(|_| 120);
        assert!(turn.iter().any(|out| matches!(out,
            Out::Result { context_window, .. } if *context_window == window
        )));
        let calls: Vec<_> = turn
            .iter()
            .filter_map(|out| match out {
                Out::Call {
                    model,
                    usage,
                    parent: None,
                } => Some((model.as_str(), *usage)),
                _ => None,
            })
            .collect();
        if opening_mode.is_some() {
            assert_eq!(
                calls,
                [(
                    "unknown",
                    Usage {
                        input_tokens: 90,
                        output_tokens: 10,
                        cache_read_tokens: 30,
                        cache_write_tokens: 0,
                        cache_writes: None,
                    }
                )]
            );
        } else {
            assert!(calls.is_empty());
        }

        let change = driver.say(Say::Mode {
            request: "plan".into(),
            mode: PermissionMode::Plan,
        });
        if let Some(mode) = live_mode {
            assert_eq!(methods(&change), ["session/set_mode"]);
            let set = sent(&change).remove(0);
            assert_eq!(set["params"], json!({"sessionId": SESSION, "modeId": mode}));
            assert!(reply(&mut driver, &set, json!({})).contains(&Out::Ack {
                request_id: "plan".into(),
                error: None,
            }));
        } else {
            assert!(sent(&change).is_empty());
            assert!(matches!(&change[..], [Out::Ack { request_id, error: Some(_) }] if request_id == "plan"));
        }
    }
}

fn reply(driver: &mut Driver, request: &Value, result: Value) -> Vec<Out> {
    driver.read(&json!({"jsonrpc":"2.0","id":request["id"],"result":result}).to_string())
}

#[test]
fn a_profile_without_admission_keeps_its_existing_open_path() {
    use crate::process::Spawn;

    for resume in [false, true] {
        let mut driver = antigravity(&Start { resume, ..start() });
        let startup = driver
            .limit_project_settings(
                PathBuf::from("/work/repo"),
                &mut Spawn {
                    program: "agy".into(),
                    args: Vec::new(),
                    cwd: PathBuf::from("/work/repo"),
                    env: HashMap::new(),
                },
                None,
            )
            .expect("unrestricted profile");
        assert!(startup.is_none());
        let init = sent(&driver.open()).remove(0);
        let out = driver.read(
            &json!({"jsonrpc": "2.0", "id": init["id"],
                    "result": {"protocolVersion": 1, "agentCapabilities": {"loadSession": true}}})
            .to_string(),
        );
        assert_eq!(methods(&out), [if resume { "session/load" } else { "session/new" }]);
        assert!(driver.wake_at(tokio::time::Instant::now()).is_none());
    }
}
