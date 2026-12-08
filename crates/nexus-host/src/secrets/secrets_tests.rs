use serde_json::json;

use super::*;

#[tokio::test]
async fn startup_learns_the_token_from_the_gh_command() {
    let secrets = HistorySecrets::default();
    let mut gh = nexus_workbench::process::command("/bin/sh");
    gh.args(["-c", "test -z \"$GH_TOKEN$GITHUB_TOKEN\" && printf 'fake-gh-login\\n'"])
        .env("GH_TOKEN", "fake-override-one")
        .env("GITHUB_TOKEN", "fake-override-two");
    secrets.remember_gh_token(gh).await;
    assert!(secrets.hides("fake-gh-login"));
    assert!(!secrets.hides("fake-override-one"));
}

#[test]
fn mcp_credentials_keep_ordinary_environment_and_url_values() {
    let secrets = HistorySecrets::default();
    let servers = json!({
        "test": {
            "env": { "CUSTOM_ToKeN": "fake-env-value", "WORKSPACE": "/home/nexus/workspace" },
            "headers": {
                "X-Custom-ToKeN": "fake-header-value",
                "authorization": "Bearer fake-bearer-value",
                "Cookie": "fake-cookie-value",
                "Content-Type": "application/json",
                "x-custom-header": "plain-header-value",
            },
            "url": "https://fake-user:fake%2Fpassword@example.invalid/mcp?access%5Ftoken=fake%2Bquery&auth=fake+auth-value&other=ordinary+query",
        },
    });
    secrets.remember_mcp_credentials(servers.as_object().expect("servers"));
    for value in [
        "fake-env-value",
        "fake-header-value",
        "fake-bearer-value",
        "fake-cookie-value",
        "fake%2Fpassword",
        "fake/password",
        "fake%2Bquery",
        "fake+query",
        "fake auth-value",
    ] {
        assert!(secrets.hides(value), "fake value remained visible: {value}");
    }
    for value in [
        "/home/nexus/workspace",
        "fake-user",
        "ordinary+query",
        "ordinary query",
        "example.invalid",
        "application/json",
        "plain-header-value",
    ] {
        assert!(!secrets.hides(value), "ordinary text was redacted: {value}");
    }
}

#[test]
fn provider_env_learns_the_auth_token_and_custom_header_value() {
    let secrets = HistorySecrets::default();
    let headers = "X-API-Key: fake-custom-token\nContent-Type: application/json";
    let env = HashMap::from([
        (
            nexus_credentials::ANTHROPIC_AUTH_ENV.into(),
            "fake-provider-token".into(),
        ),
        (ANTHROPIC_CUSTOM_HEADERS.into(), headers.into()),
        ("ANTHROPIC_BASE_URL".into(), "https://ordinary.example.invalid".into()),
    ]);
    secrets.remember_agent_env(&env);
    assert!(secrets.hides("fake-provider-token") && secrets.hides("fake-custom-token") && secrets.hides(headers));
    assert!(!secrets.hides("https://ordinary.example.invalid") && !secrets.hides("application/json"));
}
