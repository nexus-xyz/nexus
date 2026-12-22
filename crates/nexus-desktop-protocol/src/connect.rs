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
    use nexus_protocol_client::transport::BrowserTransport;

    let runtime = crate::GpuiRuntime::new(cx.background_executor().clone());
    let (client, driver) = Client::new(config, BrowserTransport::new(url), runtime);
    // The browser's socket belongs to the page's thread, so the driver runs there. It ends after the last handle.
    cx.foreground_executor().spawn(driver.run()).detach();
    client
}
