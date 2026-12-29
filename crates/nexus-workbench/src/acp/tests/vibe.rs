use super::*;
use crate::harness::vibe;

fn reply(driver: &mut dyn Protocol, request: &Value, result: Value) -> Vec<Out> {
    driver.read(&json!({"jsonrpc":"2.0", "id":request["id"], "result":result}).to_string())
}

fn request(out: &[Out], method: &str) -> Value {
    sent(out)
        .into_iter()
        .find(|item| item["method"] == method)
        .unwrap_or_else(|| panic!("missing {method}: {out:?}"))
}

fn begin(driver: &mut dyn Protocol, http: bool) -> Vec<Out> {
    let initialize = request(&driver.open(), "initialize");
    reply(
        driver,
        &initialize,
        json!({
            "protocolVersion":1, "agentCapabilities":{"loadSession":true,"mcpCapabilities":{"http":http}}
        }),
    )
}

fn config(mode: &str, model: &str, thinking: &str, levels: &[&str]) -> Value {
    json!({
        "modes":{"currentModeId":mode,"availableModes":[{"id":"ask"},{"id":"accept-edits"},
            {"id":"smart-approve"},{"id":"auto-approve"}]},
        "configOptions":[
            {"id":"model","currentValue":model,"options":[{"value":"fake"},{"value":"fake2"}]},
            {"id":"thinking","currentValue":thinking,
             "options": levels.iter().map(|level| json!({"value":level})).collect::<Vec<_>>()},
        ]
    })
}

fn session_request(driver: &mut Driver) -> Value {
    let method = if driver.resume { "session/load" } else { "session/new" };
    request(&begin(driver, true), method)
}

fn open(driver: &mut Driver) {
    let opening = session_request(driver);
    let mut state = config("ask", "fake", "max", &["off", "max"]);
    if !driver.resume {
        state["sessionId"] = json!(SESSION);
    }
    assert!(
        reply(driver, &opening, state)
            .iter()
            .any(|out| matches!(out, Out::Init { .. }))
    );
}

pub(crate) fn bypass() -> Driver {
    let mut driver = Driver::new(
        &Start {
            mode: PermissionMode::BypassPermissions,
            ..start()
        },
        vibe::profile(),
    );
    let opening = session_request(&mut driver);
    let mut state = config("auto-approve", "fake", "max", &["max"]);
    state["modes"]["availableModes"] = json!([{"id":"auto-approve"}]);
    reply(&mut driver, &opening, state);
    prompt(&mut driver);
    driver
}

fn prompt(driver: &mut Driver) -> Vec<Out> {
    driver.say(Say::User {
        text: "hello".into(),
        images: Vec::new(),
    })
}

fn update(driver: &mut Driver, data: Value) -> Vec<Out> {
    driver.read(
        &json!({
            "jsonrpc":"2.0", "method":"session/update", "params":{"sessionId":SESSION, "update":data}
        })
        .to_string(),
    )
}

#[test]
fn signed_in_run_delivers_nexus_browser_and_http_app_servers() {
    use crate::mcp_servers::{self, AppServers};
    use crate::orchestra::Toolsets;

    let (nexus, mut values) =
        mcp_servers::builtin(&[], "nexus", "https://api.example.test", "fixture").expect("Nexus MCP server");
    let (browser, browser_values) =
        mcp_servers::browser(&[], "nexus", "127.0.0.1:1234", "fixture").expect("browser MCP server");
    values.extend(browser_values);
    let servers =
        mcp_servers::session(crate::event::SessionAgent::Vibe, &[nexus, browser], &values).expect("ACP MCP servers");
    let mut mcp =
        mcp_servers::session_entries("nexus", "127.0.0.1:1234", "fixture", &servers).with_app_servers(AppServers {
            nexus: true,
            browser: true,
            session_tools: Some(Toolsets {
                terminal: true,
                ..Default::default()
            }),
            ..Default::default()
        });
    mcp.servers
        .push(json!({"name":"nexus_app","type":"http","url":"http://127.0.0.1/mcp",
                            "headers":[{"name":"Authorization","value":"Bearer fixture"}]}));
    for http in [false, true] {
        let mut driver = Driver::new(
            &Start {
                on_subscription: true,
                ..start()
            },
            vibe::profile(),
        );
        driver.session_mcp(mcp.clone());
        let out = begin(&mut driver, http);
        if http {
            let opening = request(&out, "session/new");
            let delivered = opening["params"]["mcpServers"].as_array().expect("MCP server list");
            assert_eq!(
                delivered
                    .iter()
                    .map(|server| server["name"].as_str().expect("MCP server name"))
                    .collect::<Vec<_>>(),
                ["nexus", "nexus_browser", "nexus_app"]
            );
            assert_eq!(delivered[2]["headers"], mcp.servers[2]["headers"]);
        } else {
            assert!(out.contains(&Out::AppToolsUnavailable));
            assert!(methods(&out).is_empty());
        }
    }
}

#[test]
fn pending_prompt_waits_for_the_requested_opening_mode() {
    use PermissionMode::*;
    for (mode, native) in [
        (Default, "ask"),
        (AcceptEdits, "accept-edits"),
        (Auto, "smart-approve"),
        (BypassPermissions, "auto-approve"),
    ] {
        let mut driver = Driver::new(&Start { mode, ..start() }, vibe::profile());
        let opening = session_request(&mut driver);
        assert!(methods(&prompt(&mut driver)).is_empty());
        let reported = if mode == Auto { "ask" } else { "smart-approve" };
        let out = reply(&mut driver, &opening, config(reported, "fake", "max", &["max"]));
        assert_eq!(methods(&out), ["session/set_mode"]);
        let change = request(&out, "session/set_mode");
        assert_eq!(change["params"]["modeId"], native);
        assert_eq!(methods(&reply(&mut driver, &change, json!({}))), ["session/prompt"]);
    }
    for list in [Value::Null, json!([{"id":"smart-approve"}])] {
        let mut driver = Driver::new(&start(), vibe::profile());
        let opening = session_request(&mut driver);
        prompt(&mut driver);
        let mut state = config("smart-approve", "fake", "max", &["max"]);
        state["modes"]["availableModes"] = list;
        let out = reply(&mut driver, &opening, state);
        assert!(out.contains(&Out::Close) && methods(&out).is_empty());
        assert!(format!("{out:?}").contains("did not list ask"));
    }
    for reported in ["unknown", "smart-approve"] {
        let mut driver = Driver::new(&start(), vibe::profile());
        let opening = session_request(&mut driver);
        prompt(&mut driver);
        let mut out = reply(&mut driver, &opening, config(reported, "fake", "max", &["max"]));
        if reported == "smart-approve" {
            assert_eq!(methods(&out), ["session/set_mode"]);
            let change = request(&out, "session/set_mode");
            out = driver.read(
                &json!({
                    "jsonrpc":"2.0","id":change["id"],"error":{"code":-32602,"message":"mode refused"}
                })
                .to_string(),
            );
        }
        assert!(out.contains(&Out::Close));
        assert!(methods(&out).is_empty());
    }
}

#[test]
fn permission_uses_the_prior_call_name_and_arguments() {
    let mut driver = Driver::new(&start(), vibe::profile());
    driver.session_mcp(SessionMcp {
        servers: vec![json!({"name":"nexus_app"}), json!({"name":"other_server"})],
        ..Default::default()
    });
    open(&mut driver);
    prompt(&mut driver);
    for (id, server, tool, title) in [
        ("one", "nexus_app", "terminal_run", "a display title"),
        ("two", "other_server", "inspect", "mcp_other_server.inspect"),
        ("three", "unknown_server", "inspect", "mcp_unknown_server.inspect"),
    ] {
        let arguments = json!({"command":"ls","wait_ms":500});
        let mut data =
            json!({"sessionUpdate":"tool_call","toolCallId":id,"kind":"other","title":title,"rawInput":arguments});
        if id == "one" {
            data["_meta"] = json!({"tool_name":format!("mcp_{server}.{tool}")});
        }
        update(&mut driver, data);
        let out = driver.read(&json!({
            "jsonrpc":"2.0","id":"ask","method":"session/request_permission",
            "params":{"sessionId":SESSION,"toolCall":{"toolCallId":id},"options":[{"optionId":"yes","kind":"allow_once"}]}
        }).to_string());
        let expected = if server == "unknown_server" {
            title.to_owned()
        } else {
            format!("mcp__{server}__{tool}")
        };
        assert!(
            out.iter().any(
                |out| matches!(out, Out::Event(WbEvent::Approval { tool: name, input, .. })
            if name == &expected && input == &arguments)
            ),
            "{out:?}"
        );
    }
}

#[test]
fn load_applies_mode_model_and_listed_effort_before_prompting() {
    let start = Start {
        resume: true,
        mode: PermissionMode::Default,
        model: Some("fake2"),
        effort: Some(Effort::Medium),
        ..start()
    };
    let mut driver = Driver::new(&start, vibe::profile());
    let opening = session_request(&mut driver);
    prompt(&mut driver);
    let out = reply(
        &mut driver,
        &opening,
        config("smart-approve", "fake", "max", &["off", "max"]),
    );
    let mode = request(&out, "session/set_mode");
    let model = request(&out, "session/set_config_option");
    assert_eq!(mode["params"]["modeId"], "ask");
    assert_eq!(model["params"]["value"], "fake2");
    assert_eq!(model["params"]["configId"], "model");
    assert!(methods(&reply(&mut driver, &mode, json!({}))).is_empty());
    let out = reply(
        &mut driver,
        &model,
        config("ask", "fake2", "max", &["low", "medium", "max"]),
    );
    let thinking = request(&out, "session/set_config_option");
    assert_eq!(thinking["params"]["configId"], "thinking");
    assert_eq!(thinking["params"]["value"], "medium");
    assert_eq!(methods(&reply(&mut driver, &thinking, json!({}))), ["session/prompt"]);
    let out = driver.say(Say::Effort {
        request: "old level".into(),
        effort: Some(Effort::Disabled),
    });
    assert!(methods(&out).is_empty());
    assert!(matches!(&out[..], [Out::Ack { error: Some(_), .. }]));
}

#[test]
fn a_model_change_updates_the_pickers_levels_without_reusing_the_previous_models() {
    fn reported(out: &[Out]) -> Option<&Value> {
        out.iter().find_map(|item| match item {
            Out::Observe(value) => value.get("modelEfforts"),
            _ => None,
        })
    }

    let mut driver = Driver::new(&start(), vibe::profile());
    let opening = session_request(&mut driver);
    let mut state = config("ask", "fake", "max", &["off", "max"]);
    state["sessionId"] = json!(SESSION);
    let out = reply(&mut driver, &opening, state);
    assert_eq!(reported(&out), Some(&json!({"model":"fake","levels":["none","max"]})));

    let model = request(
        &driver.say(Say::Model {
            request: "pick".into(),
            model: Some("fake2".into()),
        }),
        "session/set_config_option",
    );
    let mut next = config("ask", "fake2", "low", &["low", "medium"]);
    next["sessionUpdate"] = json!("config_option_update");
    assert!(reported(&update(&mut driver, next.clone())).is_none());

    let out = reply(&mut driver, &model, next);
    assert_eq!(
        reported(&out),
        Some(&json!({"model":"fake2","levels":["low","medium"]}))
    );
    let thinking_only = json!({"sessionUpdate": "config_option_update", "configOptions": [{
        "id": "thinking", "currentValue": "low",
        "options": [{"group":"Available", "options":[{"value":"low"}]}]
    }]});
    assert_eq!(
        reported(&update(&mut driver, thinking_only)),
        Some(&json!({"model":"fake2","levels":["low"]}))
    );
    let mut stale = config("ask", "fake", "max", &["off", "max"]);
    stale["sessionUpdate"] = json!("config_option_update");
    assert!(reported(&update(&mut driver, stale)).is_none());
}

#[test]
fn a_titled_run_refuses_the_default_model_before_the_conversation_opens() {
    use crate::harness::Harness as _;

    let protocol = nexus_agents::Vibe.protocol(&start());
    let mut titled = crate::title::wrap(protocol, "123456789abc");
    request(&titled.open(), "initialize");
    assert_eq!(titled.live_default_model_refusal(), Some(LIVE_DEFAULT_MODEL_REFUSAL));
}

#[test]
fn launch_steps_keep_instructions_until_they_are_dropped() {
    use crate::harness::{Harness as _, SpawnFacts};

    let root = tempfile::tempdir().expect("run folders");
    let project = root.path().join("project");
    std::fs::create_dir(&project).expect("project");
    let base = root.path().join("instructions");
    let mut spawn = crate::Spawn {
        program: "fixture".into(),
        args: Vec::new(),
        env: Default::default(),
        cwd: project.clone(),
    };
    let crate::harness::Launching { protocol, steps } = nexus_agents::Vibe.launch(&start());
    let mut steps = steps.expect("Vibe launch steps");
    let mut protocol = crate::title::wrap(protocol, "123456789abc");
    steps
        .prepare_spawn(
            &mut spawn,
            protocol.as_mut(),
            &SpawnFacts {
                session_mcp: &Default::default(),
                project_settings_limited: None,
                instructions_base: Some(&base),
                startup_memory: Some("memory fixture"),
                project_instructions: Some("project fixture"),
                project_root: &project,
            },
        )
        .expect("prepare Vibe instructions");

    let opening = request(&begin(protocol.as_mut(), true), "session/new");
    let folders = opening["params"]["additionalDirectories"]
        .as_array()
        .expect("extra folders");
    let folder = std::path::Path::new(folders[0].as_str().expect("instruction folder"));
    let instructions = std::fs::read_to_string(folder.join("AGENTS.md")).expect("instructions for the live run");
    assert!(instructions.contains("memory fixture"));
    assert!(instructions.contains("project fixture"));
    drop(protocol);
    assert!(
        folder.is_dir(),
        "launch steps own the folder, even after the protocol is dropped"
    );
    drop(steps);
    assert!(!folder.exists(), "the run's cleanup removes its instructions");
}

#[test]
fn switching_to_default_during_load_keeps_the_requested_model() {
    let start = Start {
        resume: true,
        model: Some("fake2"),
        ..start()
    };
    let mut driver = Driver::new(&start, vibe::profile()).with_local_model_selection();
    let opening = session_request(&mut driver);
    let out = driver.say(Say::Model {
        request: "default".into(),
        model: None,
    });
    assert!(matches!(&out[..], [Out::Ack { error: Some(error), .. }] if error == LIVE_DEFAULT_MODEL_REFUSAL));
    let out = reply(&mut driver, &opening, config("ask", "fake", "max", &["max"]));
    let model = request(&out, "session/set_config_option");
    assert_eq!(model["params"]["value"], "fake2");
}

#[test]
fn counts_each_prompt_reply_once_after_load_and_ignores_replay() {
    let mut driver = Driver::new(
        &Start {
            resume: true,
            native_id: SESSION,
            ..start()
        },
        vibe::profile(),
    );
    let opening = session_request(&mut driver);
    assert!(
        update(
            &mut driver,
            json!({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"earlier"}})
        )
        .is_empty()
    );
    assert!(
        update(
            &mut driver,
            json!({"sessionUpdate":"usage_update","used":900,"size":1000,"_meta":{"inputTokens":900}})
        )
        .iter()
        .all(|item| !matches!(item, Out::Call { .. }))
    );
    let opening_output = reply(&mut driver, &opening, config("ask", "fake", "max", &["max"]));
    assert!(opening_output.iter().all(|item| !matches!(item, Out::Call { .. })));
    for (usage, input, cached, output) in [
        (
            json!({"inputTokens":200,"cachedReadTokens":40,"outputTokens":20}),
            160,
            40,
            20,
        ),
        (json!({"inputTokens":25,"outputTokens":7}), 25, 0, 7),
        (json!({"inputTokens":4,"cachedReadTokens":8}), 0, 8, 0),
    ] {
        let turn = request(&prompt(&mut driver), "session/prompt");
        let readings = [900, 110].map(|used| update(&mut driver, json!({"sessionUpdate":"usage_update","used":used})));
        assert!(matches!(
            readings[1].as_slice(),
            [Out::ContextUsage { used: Some(110), .. }]
        ));
        let result = json!({"stopReason":"end_turn","usage":usage});
        let out = reply(&mut driver, &turn, result.clone());
        let calls: Vec<_> = out
            .iter()
            .filter_map(|out| match out {
                Out::Call { usage, .. } => Some((usage.input_tokens, usage.cache_read_tokens, usage.output_tokens)),
                _ => None,
            })
            .collect();
        assert_eq!(calls, [(input, cached, output)]);
        assert!(reply(&mut driver, &turn, result).is_empty());
    }
}

#[test]
fn cancel_finishes_one_turn_before_the_next_prompt() {
    let mut driver = Driver::new(&start(), vibe::profile());
    open(&mut driver);
    let turn = request(&prompt(&mut driver), "session/prompt");
    assert!(methods(&prompt(&mut driver)).is_empty());
    let interrupted = driver.say(Say::Interrupt { request: "stop".into() });
    assert_eq!(request(&interrupted, "session/cancel")["params"]["sessionId"], SESSION);
    let end = reply(&mut driver, &turn, json!({"stopReason":"cancelled"}));
    assert!(
        end.iter()
            .any(|out| matches!(out, Out::Result { interrupted: true, .. }))
    );
}

#[test]
fn a_signed_out_open_explains_how_to_sign_in() {
    let mut driver = Driver::new(&start(), vibe::profile());
    let opening = session_request(&mut driver);
    let out = driver.read(
        &json!({
            "jsonrpc":"2.0","id":opening["id"],"error":{"code":-32000,"message":"Sign in to Mistral to continue."}
        })
        .to_string(),
    );
    assert!(
        out.iter()
            .any(|out| matches!(out, Out::Event(WbEvent::Error { text, .. }) if text.contains("vibe --setup")))
    );
    assert!(out.contains(&Out::Close));
}

mod approval_deadline;
mod plan;
mod project;
