//! The app's tools for the agents of a person's own server, served by this binary, which a server has in
//! place of the desktop app's. `nexus-host --mcp` is the built-in `nexus` server: Gateway's tools as the server's
//! sign-in, and the pull request tools and `request_secret` relayed to the app through the host's socket
//! (`app_relay`). `--browser-mcp` relays the session's browser tools there too, and `--mcp-launch=<name>` starts one
//! of a run's servers for an agent that takes them in its session. Each is `nexus_workbench`'s, as the desktop app runs
//! them, so the host stays a static binary with no keychain or GUI code.

use std::path::PathBuf;
use std::time::Duration;

use nexus_client::{Client, Method, Result, Transport};
use nexus_workbench::mcp_bridge::{app_socket_env, gemini_schema, relay_to_app, serve_lines};
use nexus_workbench::mcp_servers::{ANTIGRAVITY_CLIENT, CLIENT_VAR, SERVE_ARG, TOKEN_VAR, URL_VAR};
use serde_json::Value;

use crate::files::Paths;
use crate::secrets::UNAVAILABLE;

pub(crate) const REDACTION_DIR_ARG: &str = "--mcp-redaction-dir=";
pub(crate) const REDACT_CALL: &str = "host_redact_mcp_body";

/// Serves one of the app's tools when `args` start one of them, and answers its exit code; `None` otherwise.
pub fn serve(args: &[String]) -> Option<i32> {
    if args.iter().any(|arg| arg == SERVE_ARG) {
        let paths = args
            .iter()
            .find_map(|arg| arg.strip_prefix(REDACTION_DIR_ARG))
            .map(PathBuf::from)
            .map(Paths::at);
        return Some(builtin(paths.as_ref()));
    }
    nexus_workbench::mcp_bridge::serve_browser().or_else(nexus_workbench::mcp_launch::serve)
}

/// The built-in `nexus` server on stdin and stdout, as the desktop app's `--mcp` serves it.
fn builtin(redaction: Option<&Paths>) -> i32 {
    let (Ok(url), Ok(token)) = (std::env::var(URL_VAR), std::env::var(TOKEN_VAR)) else {
        eprintln!("nexus-host {SERVE_ARG}: start it from a Nexus session ({URL_VAR} and {TOKEN_VAR}).");
        return 1;
    };
    nexus_client::install_tls();
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
        return 1;
    };
    let version = crate::VERSION;
    let gateway = |api_key: Option<String>, headers: Vec<(String, String)>| {
        nexus_client::Client::new(nexus_client::ClientOptions {
            headers,
            client: Some(format!("host-mcp/{version}")),
            ..crate::gateway::client_options(&url, api_key)
        })
    };
    let plain = |api_key: Option<String>, method: nexus_client::Method, path: &str, body: Option<Value>| {
        runtime.block_on(call_gateway(
            gateway(api_key, Vec::new()),
            redaction,
            method,
            path,
            body,
        ))
    };
    // Connector changes go as this session's own agent link, as from the desktop app's built-in server.
    let label = match std::env::current_dir()
        .ok()
        .and_then(|dir| dir.file_name().map(|name| name.to_string_lossy().to_string()))
    {
        Some(folder) => format!("Nexus server session in {folder}"),
        None => "Nexus server session".to_string(),
    };
    let session = nexus_client::mcp::SessionLink::new(Some(token.clone()), label);
    let unfenced = |method: nexus_client::Method, path: &str, headers: Vec<(String, String)>, body: Option<Value>| {
        let with_headers = |api_key: Option<String>, method: nexus_client::Method, path: &str, body: Option<Value>| {
            runtime.block_on(call_gateway(
                gateway(api_key, headers.clone()),
                redaction,
                method,
                path,
                body,
            ))
        };
        session.call(&plain, &with_headers, method, path, body)
    };
    let fence = nexus_client::fence::Fence::from_env(|name| std::env::var(name).ok());
    let send = nexus_client::mcp::fenced(fence.as_ref(), &unfenced);
    // Set when the host gave the run its socket. A loopback address only.
    let relay = app_socket_env().map(|(address, token)| move |message: &Value| relay_to_app(&address, &token, message));
    let relay = relay.as_ref().map(|relay| relay as &dyn Fn(&Value) -> Value);
    let mut tools = nexus_client::mcp::tools();
    // Antigravity's Gemini models take one type per property, or refuse the whole request.
    if std::env::var(CLIENT_VAR).is_ok_and(|client| client == ANTIGRAVITY_CLIENT) {
        for tool in &mut tools {
            gemini_schema(&mut tool.input_schema);
        }
    }
    serve_lines(
        std::io::stdin().lock(),
        &mut |line| println!("{line}"),
        &|message| nexus_client::mcp::handle(&tools, version, message, &send),
        relay,
    );
    session.end(&plain);
    0
}

async fn call_gateway(
    client: Client,
    redaction: Option<&Paths>,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> Result<Value> {
    let body = match (redaction, body) {
        (Some(paths), Some(body)) if stores_content(&method, path) => Some(redact(paths, body).await?),
        (_, body) => body,
    };
    client.call(method, path, body).await
}

fn stores_content(method: &Method, path: &str) -> bool {
    *method == Method::POST
        && (matches!(path, "/v1/pages" | "/v1/agent-links")
            || path
                .strip_prefix("/v1/pages/")
                .and_then(|suffix| suffix.split_once('/'))
                .is_some_and(|(_, suffix)| suffix == "versions"))
}

async fn redact(paths: &Paths, body: Value) -> Result<Value> {
    async fn call(paths: &Paths, body: Value) -> std::result::Result<Value, String> {
        let token = tokio::fs::read_to_string(paths.token())
            .await
            .map_err(|error| error.to_string())?;
        if let Ok(port) = tokio::fs::read_to_string(paths.port()).await {
            let port = port.trim().parse::<u16>().map_err(|error| error.to_string())?;
            let stream = tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
                .await
                .map_err(|error| error.to_string())?;
            let mut host = crate::client::connect(stream, token.trim()).await?;
            host.call(REDACT_CALL, body).await.0
        } else {
            let stream = tokio::net::UnixStream::connect(paths.socket())
                .await
                .map_err(|error| error.to_string())?;
            let mut host = crate::client::connect(stream, token.trim()).await?;
            host.call(REDACT_CALL, body).await.0
        }
    }
    tokio::time::timeout(Duration::from_secs(5), call(paths, body))
        .await
        .ok()
        .and_then(std::result::Result::ok)
        .ok_or_else(|| Transport::Other(UNAVAILABLE.into()).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cloud_tool_writes_use_the_hosts_current_secrets() {
        use serde_json::json;
        const TOKEN: &str = "fake-page-content-token";
        let dir = tempfile::tempdir().expect("host folder");
        let paths = Paths::at(dir.path().into());
        let home = dir.path().into();
        let (stop, done) = tokio::sync::watch::channel(false);
        let (ready, listening) = tokio::sync::oneshot::channel();
        let host = tokio::spawn(crate::serve(
            paths.clone(),
            home,
            crate::Listen::Socket,
            done,
            nexus_workbench::process::Shell::sh(),
            |_| {
                let _ = ready.send(());
            },
        ));
        listening.await.expect("host is listening");
        let (url, seen) = crate::test_http::gateway(3, |_, _| json!({})).await;
        let client = Client::new(crate::gateway::client_options(&url, None));
        let body = json!({ "title": format!("Page {TOKEN}"), "content": format!("Report: {TOKEN}") });
        crate::files::save_private(
            &paths.dir.join(nexus_credentials::AGENT_ENV_FILE),
            &format!("GH_TOKEN={TOKEN}\n"),
        )
        .expect("test credentials");

        for path in ["/v1/pages", "/v1/pages/art_test/versions"] {
            call_gateway(client.clone(), Some(&paths), Method::POST, path, Some(body.clone()))
                .await
                .expect("page write");
        }

        call_gateway(
            client,
            Some(&paths),
            Method::POST,
            "/v1/agent-links",
            Some(json!({ "label": format!("Session in {TOKEN}") })),
        )
        .await
        .expect("agent link");

        let mut requests = seen.await.expect("tool requests");
        let (route, bytes) = requests.pop().expect("link request");
        assert_eq!(route, "POST /v1/agent-links");
        let sent: Value = serde_json::from_slice(&bytes).expect("link JSON");
        assert_eq!(sent["label"], "Session in [redacted]");
        for ((route, bytes), path) in requests.into_iter().zip(["/v1/pages", "/v1/pages/art_test/versions"]) {
            assert_eq!(route, format!("POST {path}"));
            let sent: Value = serde_json::from_slice(&bytes).expect("page JSON");
            assert_eq!(
                sent,
                json!({ "title": "Page [redacted]", "content": "Report: [redacted]" })
            );
        }
        assert_eq!(body["content"], format!("Report: {TOKEN}"));
        stop.send(true).expect("stop host");
        host.await.expect("host task").expect("host stopped");
    }

    #[test]
    fn other_arguments_start_none_of_the_tools() {
        assert_eq!(serve(&["serve".to_string()]), None);
        assert_eq!(serve(&["status".to_string(), "--json".to_string()]), None);
    }
}
