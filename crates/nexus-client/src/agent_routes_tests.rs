use super::*;

#[test]
fn paths_name_each_route_once() {
    assert_eq!(ACCESS, "/v1/agents/access");
    assert_eq!(SESSIONS, "/v1/agents/sessions");
    assert_eq!(CLOUD_SESSIONS, "/v1/sessions");
}

#[test]
fn a_child_session_path_encodes_its_id() {
    assert_eq!(conversation_children("c_1"), "/v1/agents/conversations/c_1/children");
    assert_eq!(
        conversation_children("a/../b"),
        "/v1/agents/conversations/a%2F..%2Fb/children"
    );
    assert_eq!(session("cs_1"), "/v1/sessions/cs_1");
    assert_eq!(session("a/b"), "/v1/sessions/a%2Fb");
    assert_eq!(session_stop("cs_1"), "/v1/sessions/cs_1/stop");
    assert_eq!(
        cloud_history_events("cm_1", "t_1"),
        "/v1/cloud/machines/cm_1/history/t_1/events"
    );
    assert_eq!(session_messages("cs_1"), "/v1/sessions/cs_1/messages");
    assert_eq!(session_approvals("cs_1"), "/v1/sessions/cs_1/approvals");
    assert_eq!(session_take_over("cs_1"), "/v1/sessions/cs_1/take-over");
    assert_eq!(session_hand_back("a/b"), "/v1/sessions/a%2Fb/hand-back");
}

#[test]
fn an_agent_session_key_comes_only_from_gateways_answer() {
    assert_eq!(agent_session_token("ags_1"), "/v1/agents/sessions/ags_1/token");
    assert_eq!(agent_session_token("a/b"), "/v1/agents/sessions/a%2Fb/token");
    let answer = serde_json::json!({ "token": "nxa_abc.def", "expiresAt": "2026-12-11T00:00:00.000Z" });
    assert_eq!(agent_session_key(Some(&answer)).as_deref(), Some("nxa_abc.def"));
    assert_eq!(agent_session_key(None), None);
    assert_eq!(agent_session_key(Some(&serde_json::json!({}))), None);
    assert_eq!(
        agent_session_key(Some(&serde_json::json!({ "token": "nx_person" }))),
        None
    );
    assert_eq!(agent_session_key(Some(&serde_json::json!({ "token": "nxa_" }))), None);
}

fn refused(status: u16, body: serde_json::Value) -> Result<serde_json::Value, crate::Error> {
    Err(crate::error::core_error(status, &body).into())
}

#[test]
fn only_a_5xx_a_transport_failure_or_a_malformed_answer_stops_the_launch() {
    use crate::error::Transport;
    use serde_json::json;
    let minted = mint_result(Ok(json!({ "token": "nxa_abc.def" })));
    assert_eq!(minted, (Mint::Minted, AgentKey::Session("nxa_abc.def".into())));
    assert_eq!(Mint::Minted.warning(), None);
    // Session keys off: the route answers 404 (or 405), and the agent runs on the launch's own key, quietly.
    for off in [
        refused(
            404,
            json!({ "error": { "message": "no such endpoint", "code": "not_found" } }),
        ),
        refused(404, json!({})),
        refused(405, json!({})),
    ] {
        assert_eq!(mint_result(off), (Mint::NotOffered, AgentKey::SignIn));
    }
    assert_eq!(Mint::NotOffered.warning(), None);
    // A cloud machine's key may not mint one: its own key, with a warning.
    let machine = mint_result(refused(
        403,
        json!({ "error": { "message": "a cloud machine's token acts only on its own machine", "code": MACHINE_TOKEN_SCOPE } }),
    ));
    assert_eq!(machine, (Mint::MachineScope, AgentKey::SignIn));
    assert!(
        Mint::MachineScope
            .warning()
            .is_some_and(|warning| warning.contains(MACHINE_TOKEN_SCOPE))
    );
    // Any other refusal keeps the launch's own key too, with a warning.
    for (status, code) in [
        (401, None),
        (403, Some("agent_session_token")),
        (404, Some("session_not_found")),
    ] {
        let body = match code {
            Some(code) => json!({ "error": { "message": "refused", "code": code } }),
            None => json!({}),
        };
        let (mint, launch) = mint_result(refused(status, body));
        let expected = Mint::Refused {
            status,
            code: code.map(String::from),
        };
        assert!(mint.warning().is_some());
        assert_eq!(mint, expected);
        assert_eq!(launch, AgentKey::SignIn);
    }
    // Anything else stops the launch.
    for (case, failed) in [
        refused(500, json!({})),
        refused(502, json!({})),
        refused(
            503,
            json!({ "error": { "message": "draining", "code": "unavailable" } }),
        ),
        Err(Transport::Timeout.into()),
        Err(Transport::Unreachable("connection refused".into()).into()),
        Err(Transport::Other("body is not JSON".into()).into()),
        Ok(json!({})),
        Ok(json!({ "token": "nx_person" })),
        Ok(json!({ "token": "nxa_" })),
    ]
    .into_iter()
    .enumerate()
    {
        let (mint, launch) = mint_result(failed);
        assert!(matches!(mint, Mint::Failed(_)), "case {case}");
        assert_eq!(launch, AgentKey::None, "case {case}");
    }
}

#[test]
fn an_agent_key_s_debug_names_only_its_kind() {
    assert_eq!(
        format!("{:?}", AgentKey::Session("nxa_abc.def".into())),
        "AgentKey::Session(..)"
    );
    assert_eq!(format!("{:?}", AgentKey::SignIn), "AgentKey::SignIn");
}

#[test]
fn the_launch_key_is_the_session_s_the_sign_in_s_or_none() {
    use crate::agent_entries::Agent;
    use crate::agents::Route;
    assert_eq!(AgentKey::Session("nxa_a.b".into()).key("nx_person"), "nxa_a.b");
    assert_eq!(AgentKey::SignIn.key("nx_person"), "nx_person");
    assert_eq!(AgentKey::None.key("nx_person"), "");
    for route in [Route::Gateway, Route::Subscription] {
        assert_eq!(key_without_session(Agent::Claude, route), None);
        assert_eq!(key_without_session(Agent::Codex, route), None);
        assert_eq!(key_without_session(Agent::Antigravity, route), Some(AgentKey::None));
        assert_eq!(key_without_session(Agent::Grok, route), Some(AgentKey::None));
    }
    // OpenCode through Gateway asks for a session key; whether it runs on it is Gateway's answer's
    // (`mint_result_for`).
    assert_eq!(key_without_session(Agent::Opencode, Route::Gateway), None);
    assert_eq!(
        key_without_session(Agent::Opencode, Route::Subscription),
        Some(AgentKey::None)
    );
}

#[test]
fn opencode_runs_on_the_session_key_only_where_it_reaches_the_chat_route() {
    use crate::agent_entries::Agent;
    use crate::error::Transport;
    use serde_json::json;
    let session = AgentKey::Session("nxa_abc.def".into());
    // Gateway says the key reaches the chat route: OpenCode runs on it.
    let on = json!({ "token": "nxa_abc.def", "expiresAt": "2026-12-11T00:00:00.000Z", CHAT_COMPLETIONS: true });
    assert_eq!(
        mint_result_for(Agent::Opencode, Ok(on)),
        (Mint::Minted, session.clone())
    );
    // Off, or a Gateway that names no such field: OpenCode keeps the launch's own key, quietly.
    for answer in [
        json!({ "token": "nxa_abc.def", CHAT_COMPLETIONS: false }),
        json!({ "token": "nxa_abc.def" }),
        json!({ "token": "nxa_abc.def", CHAT_COMPLETIONS: "true" }),
        json!({ "token": "nxa_abc.def", CHAT_COMPLETIONS: null }),
    ] {
        assert_eq!(
            mint_result_for(Agent::Opencode, Ok(answer.clone())),
            (Mint::NotReached, AgentKey::SignIn),
            "{answer}"
        );
    }
    assert_eq!(Mint::NotReached.warning(), None);
    // Claude Code and Codex call no chat route: the field changes nothing for them.
    for agent in [Agent::Claude, Agent::Codex] {
        for answer in [
            json!({ "token": "nxa_abc.def" }),
            json!({ "token": "nxa_abc.def", CHAT_COMPLETIONS: false }),
            json!({ "token": "nxa_abc.def", CHAT_COMPLETIONS: true }),
        ] {
            assert_eq!(mint_result_for(agent, Ok(answer)), (Mint::Minted, session.clone()));
        }
    }
    // OpenCode reads every other answer as the other agents do: 404/405 and other 4xx keep the launch's own key; a 5xx,
    // a transport failure or a malformed answer stops the launch.
    for off in [refused(404, json!({})), refused(405, json!({}))] {
        assert_eq!(
            mint_result_for(Agent::Opencode, off),
            (Mint::NotOffered, AgentKey::SignIn)
        );
    }
    let (mint, key) = mint_result_for(
        Agent::Opencode,
        refused(
            403,
            json!({ "error": { "message": "refused", "code": "agent_session_token" } }),
        ),
    );
    assert!(matches!(mint, Mint::Refused { status: 403, .. }), "{mint:?}");
    assert!(mint.warning().is_some());
    assert_eq!(key, AgentKey::SignIn);
    for failed in [
        refused(500, json!({})),
        refused(503, json!({})),
        Err(Transport::Timeout.into()),
        Err(Transport::Unreachable("connection refused".into()).into()),
        Ok(json!({ CHAT_COMPLETIONS: true })),
        Ok(json!({ "token": "nx_person", CHAT_COMPLETIONS: true })),
    ] {
        let (mint, key) = mint_result_for(Agent::Opencode, failed);
        assert!(matches!(mint, Mint::Failed(_)), "{mint:?}");
        assert_eq!(key, AgentKey::None);
    }
}
