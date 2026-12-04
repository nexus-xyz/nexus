use std::time::Duration;

use serde_json::{Value, json};

pub(super) struct App {
    server: Value,
    client: reqwest::Client,
    runtime: tokio::runtime::Runtime,
}

impl App {
    pub(super) fn new(servers: &Value) -> Self {
        let server = servers
            .as_array()
            .expect("ACP MCP servers")
            .iter()
            .find(|server| server["name"] == "nexus_app")
            .expect("the run's app MCP server");
        assert_eq!(server["type"], "http");
        nexus_client::install_tls();
        Self {
            server: server.clone(),
            client: reqwest::Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(5))
                .build()
                .expect("MCP client"),
            runtime: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("MCP runtime"),
        }
    }

    pub(super) fn request(&self, method: &str, params: Value) -> Value {
        let url = self.server["url"].as_str().expect("server URL");
        assert!(url.starts_with("http://127.0.0.1:"));
        let mut request = self.client.post(url).header("Content-Type", "application/json");
        for pair in self.server["headers"].as_array().expect("server headers") {
            request = request.header(
                pair["name"].as_str().expect("header name"),
                pair["value"].as_str().expect("header value"),
            );
        }
        let reply = self.runtime.block_on(async {
            request
                .body(json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string())
                .send()
                .await
                .expect("MCP request")
                .error_for_status()
                .expect("MCP status")
                .text()
                .await
                .expect("MCP body")
        });
        let reply: Value = serde_json::from_str(&reply).expect("MCP reply");
        assert!(reply.get("error").is_none(), "{reply}");
        reply["result"].clone()
    }
}
