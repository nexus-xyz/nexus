use super::*;

fn answer() -> Value {
    json!({ "maker": "claude", "token": "fixture-token", "version": "v1" })
}

#[test]
fn an_answer_is_read_for_its_own_maker_only() {
    let login = read(answer(), "claude").expect("read").expect("a login");
    assert_eq!((login.token.as_str(), login.version.as_str()), ("fixture-token", "v1"));
    assert!(!format!("{login:?}").contains("fixture-token"));
    assert_eq!(read(answer(), "chatgpt"), Ok(None));
}

/// Codex takes the workspace beside the token: without it, the sign-in would fail inside Codex.
#[test]
fn a_chatgpt_answer_names_its_account() {
    let mut chatgpt = json!({ "maker": "chatgpt", "token": "fixture-token", "version": "v1", "accountId": "acct_1" });
    let login = read(chatgpt.clone(), "chatgpt").expect("read").expect("a login");
    assert_eq!(login.account_id.as_deref(), Some("acct_1"));
    chatgpt["accountId"] = Value::Null;
    assert!(read(chatgpt, "chatgpt").is_err());
}

/// The error goes to the session's log: it must not repeat what the answer held.
#[test]
fn an_answer_it_cannot_read_is_an_error_with_no_token() {
    for wrong in [
        json!({ "maker": "claude", "token": "fixture-token" }),
        json!({ "maker": "claude", "token": { "fixture-token": 1 }, "version": "v1" }),
        json!({ "maker": "claude", "token": "", "version": "v1" }),
    ] {
        let why = read(wrong, "claude").expect_err("not a login");
        assert!(!why.contains("fixture-token"), "{why}");
    }
}

/// Only the session on the login, and only an error that says its maker refused the token.
#[test]
fn a_refused_login_is_named_by_its_session() {
    let given = Given::default();
    let login = read(answer(), "claude").expect("read");
    given.started("on-login", SessionAgent::Claude, login.as_ref());
    given.started("on-none", SessionAgent::Claude, None);
    let refused = |thread, error| given.refused(thread, error).map(|(_, version)| version);
    assert_eq!(
        refused("on-login", "API Error: 401 {\"type\":\"authentication_error\"}").as_deref(),
        Some("v1")
    );
    assert_eq!(
        refused("on-login", "Not logged in · Please run /login").as_deref(),
        Some("v1")
    );
    assert_eq!(refused("on-login", "API Error: 429 usage limit reached"), None);
    assert_eq!(refused("on-none", "Not logged in · Please run /login"), None);

    // The session starts again on no login: its next error is not the login's.
    given.started("on-login", SessionAgent::Claude, None);
    assert_eq!(refused("on-login", "Not logged in · Please run /login"), None);
}

/// Every other refusal stops the start: a login may be named.
#[test]
fn only_two_refusals_mean_no_login() {
    assert!(no_login(404, None));
    assert!(no_login(403, Some("not_machine_token")));
    for (status, code) in [
        (403, Some("plan_logins_off")),
        (403, None),
        (409, Some("plan_login_reconnect")),
        (500, None),
    ] {
        assert!(!no_login(status, code), "{status} {code:?}");
    }
}
