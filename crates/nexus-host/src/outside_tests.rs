use std::sync::Arc;
use std::time::Duration;

use nexus_desktop_core::settings_file::SettingsFile;
use nexus_remote::client::Connection;
use serde_json::{Value, json};
use tokio::sync::watch;

use super::*;

const OUTSIDE: &str = "outside-token-of-the-fixture-0123456789";

/// Waits up to ten seconds for `done`.
async fn until(what: &str, done: impl Fn() -> bool) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(tokio::time::Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn saved(file: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

#[tokio::test]
async fn the_switch_writes_a_new_token_and_takes_it_away() {
    let dir = tempfile::tempdir().expect("a folder");
    let settings = SettingsFile {
        path: dir.path().join("settings.json"),
    };
    let switch = |on: bool| std::fs::write(&settings.path, json!({"outsideAccess": on}).to_string()).expect("saved");
    let file = dir.path().join(FILE);
    switch(false);
    std::fs::write(&file, "left by an engine that did not stop").expect("a stale file");
    let gate = Gate::default();
    let (stop, stopped) = watch::channel(false);
    let follows = nexus_task::spawn(follow(
        gate.clone(),
        settings.clone(),
        dir.path().to_path_buf(),
        Listening::Port(4321),
        stopped,
    ));
    until("the stale file goes", || !file.exists()).await;

    switch(true);
    until("the switch opens the gate", || gate.is_open() && file.exists()).await;
    let first = saved(&file).expect("the file");
    assert_eq!(first["port"], 4321);
    let token = first["token"].as_str().expect("a token").to_owned();
    assert!(gate.admits("not-the-token-of-the-fixture-0123456789").is_none());
    let mut admitted = gate.admits(&token);
    assert!(admitted.is_some());

    switch(false);
    tokio::time::timeout(Duration::from_secs(10), ended(&mut admitted))
        .await
        .expect("the access ends");
    until("the file goes", || !file.exists()).await;
    assert!(gate.admits(&token).is_none());

    switch(true);
    until("the gate opens again", || gate.is_open() && file.exists()).await;
    let second = saved(&file).expect("the file");
    assert_ne!(second["token"], first["token"], "a new token");

    let _ = stop.send(true);
    follows.await.expect("it stops");
    assert!(!file.exists(), "the engine's stop takes the file away");
}

/// A client of version 1 over a connection of its own, with `token`.
async fn open(
    server: &Arc<crate::server::Server>,
    stop: &watch::Receiver<bool>,
    token: &str,
) -> Result<(Connection, Pushes), String> {
    let (ours, theirs) = tokio::io::duplex(1 << 20);
    nexus_task::spawn(crate::server::connection(theirs, server.clone(), stop.clone()));
    let opened = nexus_remote::client::open(Box::new(ours), token, None).await;
    // The connection ends when nothing takes its pushes.
    let (connection, _, pushes) = opened.map_err(|error| error.to_string())?;
    Ok((connection, pushes))
}

type Pushes = tokio::sync::mpsc::UnboundedReceiver<nexus_remote::client::Pushed>;

#[tokio::test]
async fn on_version_1_the_outside_token_reads_the_sessions_and_nothing_else() {
    let server = Arc::new(crate::server::tests::local_service(true));
    let (_stop, stopped) = watch::channel(false);
    assert!(open(&server, &stopped, OUTSIDE).await.is_err(), "off: no token");

    server.outside.set(Some(OUTSIDE.into()));
    let (connection, _pushes) = open(&server, &stopped, OUTSIDE)
        .await
        .expect("the outside token opens it");
    connection.call("wb_threads", json!({})).await.expect("the sessions");
    for call in ["host_sign_in", "host_stop", "wb_shell_open", "wb_settings_set"] {
        let refused = connection.call(call, json!({})).await.expect_err(call);
        assert!(refused.to_string().contains(REFUSED), "{call}: {refused}");
    }
    let signs_in = json!({"gateway": "https://gateway.invalid", "token": "t", "scope": "gateway.invalid|org"});
    let (ours, theirs) = tokio::io::duplex(1 << 20);
    nexus_task::spawn(crate::server::connection(theirs, server.clone(), stopped.clone()));
    let refused = nexus_remote::client::open(Box::new(ours), OUTSIDE, Some(&signs_in)).await;
    assert!(refused.is_err(), "it never signs the engine in");

    server.outside.set(None);
    let ended = tokio::time::timeout(Duration::from_secs(10), async {
        while connection.call("wb_threads", json!({})).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    });
    ended.await.expect("turning it off ends the connection");
}
