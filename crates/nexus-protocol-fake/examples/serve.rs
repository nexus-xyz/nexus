//! Serves the fake on `127.0.0.1`, for tests that run in a browser:
//! `cargo run -p nexus-protocol-fake --example serve -- 7431`. See `nexus_protocol_fake::serve`.

#[cfg(not(target_family = "wasm"))]
#[tokio::main]
async fn main() -> std::io::Result<()> {
    let port: u16 = std::env::args()
        .nth(1)
        .and_then(|port| port.parse().ok())
        .unwrap_or(7431);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    println!("The fake server is on ws://{}/<name>", listener.local_addr()?);
    nexus_protocol_fake::serve::serve(listener).await;
    Ok(())
}

#[cfg(target_family = "wasm")]
fn main() {}
