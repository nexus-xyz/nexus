//! The organization's rule for personal plans, remembered on this computer.
//!
//! The rule lives in Nexus. While Nexus cannot be reached, the last answer Nexus gave for the same sign-in and
//! organization stands. With no answer yet, the rule is unknown, and a caller must not read that as allowed. Another
//! account, another organization and a new sign-in each start with no answer.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use nexus_client::Client;
use serde_json::{Value, json};

use crate::session_choice::sign_in_identity;

const FILE: &str = "plan-rule.json";
const SETTING: &str = "agentSubscriptions";

/// How long a read waits for Nexus when an answer is remembered: under the wait of the pages that ask
/// ([`crate::api::OVERVIEW_ORG_TIMEOUT`]).
pub(crate) const KNOWN_WAIT: Duration = Duration::from_secs(2);

/// Each organization's answer (`<gateway>|<org>`), with the sign-in Nexus gave it to.
type Rules = BTreeMap<String, Kept>;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    /// [`sign_in_identity`]: never the sign-in's token.
    sign_in: String,
    allowed: bool,
}

/// The data folders whose rules stay in memory ([`keep_in_memory`]). The lock also orders the file's writes.
static IN_MEMORY: Mutex<BTreeMap<PathBuf, Rules>> = Mutex::new(BTreeMap::new());

/// Keeps the rules of the data folder `data` in this process only, for a computer whose managed policy allows no
/// local cache. A file from before goes.
pub fn keep_in_memory(data: &Path) {
    let mut memory = IN_MEMORY.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    memory.entry(data.to_owned()).or_default();
    let _ = std::fs::remove_file(data.join(FILE));
}

/// The rule of one organization, as one sign-in knows it.
pub struct PlanRule<'a> {
    data: &'a Path,
    scope: &'a str,
    /// None without a sign-in: nothing is remembered then.
    sign_in: Option<String>,
}

impl<'a> PlanRule<'a> {
    /// The rule of `scope` (the Gateway and the organization) for the sign-in that `client` holds.
    pub fn of(data: &'a Path, scope: &'a str, client: &Client) -> Self {
        let sign_in = client.options().api_key.as_deref().map(sign_in_identity);
        Self { data, scope, sign_in }
    }

    /// Whether Nexus last told this sign-in that the organization allows personal plans.
    pub fn remembered(&self) -> Option<bool> {
        let memory = IN_MEMORY.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let read;
        let rules = match memory.get(self.data) {
            Some(rules) => rules,
            None => {
                read = self.read();
                &read
            }
        };
        let kept = rules.get(self.scope)?;
        (Some(&kept.sign_in) == self.sign_in.as_ref()).then_some(kept.allowed)
    }

    /// Keeps Nexus's answer in place of any other sign-in's. A failed write only means that a later start without
    /// Nexus knows less.
    pub fn remember(&self, allowed: bool) {
        let Some(sign_in) = self.sign_in.clone() else {
            return;
        };
        let kept = Kept { sign_in, allowed };
        let mut memory = IN_MEMORY.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(rules) = memory.get_mut(self.data) {
            rules.insert(self.scope.to_owned(), kept);
            return;
        }
        let mut rules = self.read();
        if rules.insert(self.scope.to_owned(), kept.clone()) == Some(kept) {
            return;
        }
        let written = serde_json::to_vec(&rules)
            .map_err(std::io::Error::other)
            .and_then(|bytes| nexus_client::config::write_private(&self.data.join(FILE), &bytes));
        if let Err(error) = written {
            eprintln!("nexus-workbench: {FILE}: {error}");
        }
    }

    /// Keeps the rule that the organization's settings hold, and answers with it.
    pub(crate) fn remember_from(&self, settings: &Value) -> Option<bool> {
        let allowed = settings.get(SETTING).and_then(Value::as_bool)?;
        self.remember(allowed);
        Some(allowed)
    }

    fn read(&self) -> Rules {
        std::fs::read(self.data.join(FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }
}

/// The organization's settings from Gateway. The answer's rule is remembered. While Nexus cannot be reached, the
/// answer is the remembered rule alone, when there is one. A refusal is never replaced.
pub async fn settings(client: &Client, data: &Path, scope: &str) -> nexus_client::Result<Value> {
    let rule = PlanRule::of(data, scope, client);
    let known = rule.remembered();
    let asked = client.get(nexus_client::team::ORG_SETTINGS);
    let answer = match known {
        Some(_) => tokio::time::timeout(KNOWN_WAIT, asked)
            .await
            .unwrap_or_else(|_| Err(nexus_client::Transport::Timeout.into())),
        None => asked.await,
    };
    match (answer, known) {
        (Ok(settings), _) => {
            rule.remember_from(&settings);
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

    fn client_as(url: &str, token: Option<&str>) -> Client {
        nexus_client::install_tls();
        let mut options = nexus_client::ClientOptions::new(url);
        options.api_key = token.map(String::from);
        options.retry = false;
        Client::new(options)
    }

    fn client(url: &str) -> Client {
        client_as(url, Some("nx_ada"))
    }

    #[tokio::test]
    async fn the_last_answer_stands_while_nexus_cannot_be_reached() {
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
            // Nor is it known to another account, or signed out.
            for other in [Some("nx_bob"), None] {
                let other = client_as(&url, other);
                assert!(settings(&other, data.path(), "gw|acme").await.is_err());
            }
            server.abort();
        }
    }

    #[test]
    fn an_answer_belongs_to_one_sign_in_and_one_organization() {
        let data = tempfile::tempdir().expect("data folder");
        let (ada, bob) = (client("http://gw"), client_as("http://gw", Some("nx_bob")));
        let rule = |scope, client| PlanRule::of(data.path(), scope, client);
        rule("gw|acme", &ada).remember(true);
        rule("gw|other", &ada).remember(false);
        assert_eq!(rule("gw|acme", &ada).remembered(), Some(true));
        assert_eq!(rule("gw|other", &ada).remembered(), Some(false));
        assert_eq!(rule("gw|acme", &bob).remembered(), None);

        // Bob signs in: ada's answer for the organization goes, also after ada signs in again.
        rule("gw|acme", &bob).remember(false);
        assert_eq!(rule("gw|acme", &bob).remembered(), Some(false));
        assert_eq!(rule("gw|acme", &ada).remembered(), None);

        // Signed out, nothing is read or kept.
        let signed_out = client_as("http://gw", None);
        rule("gw|acme", &signed_out).remember(true);
        assert_eq!(rule("gw|acme", &signed_out).remembered(), None);

        let file = std::fs::read_to_string(data.path().join(FILE)).expect("the file");
        assert!(!file.contains("nx_ada") && !file.contains("nx_bob"), "{file}");
    }

    #[test]
    fn without_a_local_cache_nothing_is_on_disk() {
        let data = tempfile::tempdir().expect("data folder");
        let client = client("http://gw");
        let rule = PlanRule::of(data.path(), "gw|acme", &client);
        rule.remember(true);
        keep_in_memory(data.path());
        assert!(!data.path().join(FILE).exists());
        assert_eq!(rule.remembered(), None);
        rule.remember(true);
        assert!(!data.path().join(FILE).exists());
        assert_eq!(rule.remembered(), Some(true));
    }

    #[tokio::test]
    async fn a_refusal_is_not_a_missing_connection() {
        for status in [401, 403] {
            let data = tempfile::tempdir().expect("data folder");
            let (url, server) = fake_gateway(move |_, _| (status, json!({}))).await;
            let client = client(&url);
            PlanRule::of(data.path(), "gw|acme", &client).remember(true);
            assert!(settings(&client, data.path(), "gw|acme").await.is_err());
            server.abort();
        }
    }
}
