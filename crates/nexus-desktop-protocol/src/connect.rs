//! Opens a server's connection on the platform's own socket and executor.

use nexus_protocol_client::{Client, Config};

/// Connects to `url` and stays connected until every handle and subscription is gone. The error is a wrong address.
#[cfg(not(target_family = "wasm"))]
pub fn connect(config: Config, url: &str, tokio: &tokio::runtime::Handle) -> Result<Client, String> {
    use nexus_protocol_client::TokioRuntime;
    use nexus_protocol_client::transport::TokioTransport;
    use nexus_task::SpawnBoxed as _;

    let (client, driver) = Client::new(config, TokioTransport::new(url)?, TokioRuntime::default());
    // The task ends by itself, after the last handle.
    drop(tokio.spawn_boxed(driver.run()));
    Ok(client)
}

/// Connects to `url` and stays connected until every handle and subscription is gone.
#[cfg(target_family = "wasm")]
pub fn connect(config: Config, url: &str, cx: &gpui_kit::App) -> Client {
    connect_over(config, nexus_protocol_client::transport::BrowserTransport::new(url), cx)
}

/// As [`connect`], over `transport`, such as one that wraps the browser's socket.
#[cfg(target_family = "wasm")]
pub fn connect_over(config: Config, transport: impl nexus_protocol_client::Transport, cx: &gpui_kit::App) -> Client {
    let runtime = crate::GpuiRuntime::new(cx.background_executor().clone());
    let (client, driver) = Client::new(config, transport, runtime);
    // The browser's socket belongs to the page's thread, so the driver runs there. It ends after the last handle.
    cx.foreground_executor().spawn(driver.run()).detach();
    client
}

/// Whether a Gateway that answered a plain GET of the socket's address this way has no core protocol: an older one does
/// not know the address, and one with the protocol switched off says so.
pub fn is_unsupported(status: u16, body: &[u8]) -> bool {
    let code = || {
        let answer: serde_json::Value = serde_json::from_slice(body).ok()?;
        Some(answer.pointer("/error/code")?.as_str()? == "core_socket_off")
    };
    matches!(status, 404 | 501) || (status == 503 && code().unwrap_or(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_gateway_without_the_protocol_is_unsupported() {
        assert!(is_unsupported(404, b"not found"));
        assert!(is_unsupported(
            503,
            br#"{"error":{"code":"core_socket_off","message":"Off."}}"#
        ));
        assert!(!is_unsupported(503, b"<html>busy</html>"));
        assert!(!is_unsupported(426, b""));
    }
}
