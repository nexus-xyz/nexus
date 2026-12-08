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
fn mcp_credentials_cover_arbitrary_env_and_headers_and_url_values() {
    let secrets = HistorySecrets::default();
    let servers = json!({
        "test": {
            "env": { "CUSTOM_NAME": "fake-env-value", "ADAPTER": "short" },
            "headers": { "x-custom-header": "fake-header-value", "authorization": "Bearer fake-bearer-value" },
            "url": "https://fake-user:fake%2Fpassword@example.invalid/mcp?access=fake%2Bquery&other=fake+value",
        },
    });
    secrets.remember_mcp_credentials(servers.as_object().expect("servers"));
    for value in [
        "fake-env-value",
        "fake-header-value",
        "fake-bearer-value",
        "fake-user",
        "fake%2Fpassword",
        "fake/password",
        "fake%2Bquery",
        "fake+query",
        "fake value",
    ] {
        assert!(secrets.hides(value), "fake value remained visible: {value}");
    }
    assert!(!secrets.hides("short") && !secrets.hides("example.invalid"));
}
