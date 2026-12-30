//! The CLI is a client of the Nexus API: its dependency tree holds no Gateway server crate. An open-source export of
//! the CLI must build without the server's billing, connectors, data access and Postgres store.

use std::process::Command;

/// The workspace crates the CLI may link: the client core and what it builds on, and the desktop's workbench. A new one
/// goes here only if it is client code that the open-source export can publish: not the model catalog (`nexus-catalog`),
/// which holds model prices and stays closed.
const ALLOWED: &[&str] = &[
    "nexus-agents",
    // The Assistant's rules, which nexus-desktop-core held before and still links: client code, MIT, no I/O.
    "nexus-assistant",
    "nexus-cli",
    "nexus-client",
    // The transport-free half of nexus-client (URLs, chat calls, SSE, errors), shared with the browser app: client code.
    "nexus-client-core",
    "nexus-credentials",
    // Parses local setup files and MCP proposals. MIT, with no Nexus dependencies.
    "nexus-importers",
    // The engine that runs Code sessions, which `nexus sessions` runs itself with no desktop app, and what it builds on:
    // client code, MIT.
    "nexus-host",
    "nexus-remote",
    "nexus-desktop-core",
    "nexus-desktop-updates",
    "nexus-desktop-values",
    // The OS keychain stores nexus-desktop-core reads (keyring-core with the Secret Service store on zbus 6): client
    // code with no Nexus dependencies.
    "nexus-keyring",
    "nexus-pull-requests",
    // The device link's wire (handshake, framing, transports): client code with no Nexus dependencies.
    "nexus-link",
    "nexus-local-agents",
    // Finds the processes an agent run left behind by the mark in their environment: client code, MIT, only libc.
    "nexus-process-tree",
    // The core protocol's wire types, which the workbench's turn results answer in: client code, MIT, no I/O.
    "nexus-protocol",
    // The core protocol's client and, for tests, its fake server: client code, MIT.
    "nexus-protocol-client",
    "nexus-protocol-fake",
    "nexus-providers",
    // Reads this computer's processes and disk use (the workbench's Resources actions): client code, MIT.
    "nexus-resources",
    // The workbench's plain session data (events, summaries), shared with the browser app: client code, MIT.
    "nexus-session-types",
    "nexus-agent-memory",
    // Starts tokio tasks boxed, so tokio's task code compiles once: client code, MIT, only tokio.
    "nexus-task",
    "nexus-workbench",
];

#[test]
fn the_cli_links_no_server_crate() {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let output = Command::new(cargo)
        .args([
            "tree",
            "--locked",
            "-p",
            "nexus-cli",
            "-e",
            "normal,build,dev",
            "--prefix",
            "none",
            "--format",
            "{p}",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo tree runs");
    assert!(
        output.status.success(),
        "cargo tree failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let tree = String::from_utf8(output.stdout).expect("utf-8");
    let mut found: Vec<&str> = tree
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| name.starts_with("nexus-") && !ALLOWED.contains(name))
        .collect();
    found.sort_unstable();
    found.dedup();
    assert!(
        found.is_empty(),
        "nexus-cli depends on server or closed crates: {found:?} (`cargo tree -p nexus-cli -i <crate>`)"
    );
}
