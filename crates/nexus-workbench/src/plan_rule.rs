//! The organization's rule for personal plans, remembered on this computer.
//!
//! The rule lives in Nexus. While Nexus cannot be reached, the last answer Nexus gave for the same sign-in and
//! organization stands. With no answer yet, the rule is unknown, and a caller must not read that as allowed.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use nexus_client::Client;
use serde_json::{Value, json};

const FILE: &str = "plan-rule.json";
const SETTING: &str = "agentSubscriptions";

/// How long a read waits for Nexus when an answer is remembered: under the wait of the pages that ask
/// ([`crate::api::OVERVIEW_ORG_TIMEOUT`]).
const KNOWN_WAIT: Duration = Duration::from_secs(2);

static WRITING: Mutex<()> = Mutex::new(());

fn read(data: &Path) -> BTreeMap<String, bool> {
    std::fs::read(data.join(FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Whether Nexus last said that `scope` (the Gateway and the organization) allows personal plans.
pub fn remembered(data: &Path, scope: &str) -> Option<bool> {
    read(data).get(scope).copied()
}

/// Keeps Nexus's answer for `scope`. A failed write only means that a later start without Nexus knows less.
pub fn remember(data: &Path, scope: &str, allowed: bool) {
    let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut rules = read(data);
    if rules.insert(scope.to_owned(), allowed) == Some(allowed) {
        return;
    }
    let written = serde_json::to_vec(&rules)
        .map_err(std::io::Error::other)
        .and_then(|bytes| nexus_client::config::write_private(&data.join(FILE), &bytes));
    if let Err(error) = written {
        eprintln!("nexus-workbench: {FILE}: {error}");
    }
}

/// The organization's settings from Gateway. The answer's rule is remembered. While Nexus cannot be reached, the
/// answer is the remembered rule alone, when there is one.
pub async fn settings(client: &Client, data: &Path, scope: &str) -> nexus_client::Result<Value> {
    let known = remembered(data, scope);
    let asked = client.get(nexus_client::team::ORG_SETTINGS);
    let answer = match known {
        Some(_) => tokio::time::timeout(KNOWN_WAIT, asked)
            .await
            .unwrap_or_else(|_| Err(nexus_client::Transport::Timeout.into())),
        None => asked.await,
    };
    match (answer, known) {
        (Ok(settings), _) => {
            if let Some(allowed) = settings.get(SETTING).and_then(Value::as_bool) {
                remember(data, scope, allowed);
            }
            Ok(settings)
        }
        (Err(error), Some(allowed)) if error.is_unreachable() => Ok(json!({ SETTING: allowed })),
        (Err(error), _) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_launch::test_gateway::fake_gateway;

    fn client(url: &str) -> Client {
        let mut options = nexus_client::ClientOptions::new(url);
        options.retry = false;
        Client::new(options)
    }

    #[tokio::test]
    async fn the_last_answer_stands_while_nexus_cannot_be_reached() {
        nexus_client::install_tls();
        for allowed in [true, false] {
            let data = tempfile::tempdir().expect("data folder");
            let (url, server) = fake_gateway(move |_, _| (200, json!({ SETTING: allowed, "other": 1 }))).await;
            let read = settings(&client(&url), data.path(), "gw|acme").await;
            assert_eq!(read, Ok(json!({ SETTING: allowed, "other": 1 })));
            server.abort();

            let (url, server) = fake_gateway(|_, _| (503, json!({}))).await;
            let read = settings(&client(&url), data.path(), "gw|acme").await;
            assert_eq!(read, Ok(json!({ SETTING: allowed })));
            // Another organization's rule is not known.
            assert!(settings(&client(&url), data.path(), "gw|other").await.is_err());
            server.abort();
        }
    }

    #[tokio::test]
    async fn a_refusal_is_not_a_missing_connection() {
        nexus_client::install_tls();
        let data = tempfile::tempdir().expect("data folder");
        remember(data.path(), "gw|acme", true);
        let (url, server) = fake_gateway(|_, _| (401, json!({}))).await;
        assert!(settings(&client(&url), data.path(), "gw|acme").await.is_err());
        server.abort();
    }
}
