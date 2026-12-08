use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use nexus_credentials::Kind;
use serde_json::{Map, Value};

use super::redact::Redactor;

/// Values already seen by the host. Keep rotations in memory for events waiting to upload.
#[derive(Clone, Default)]
pub(crate) struct HistorySecrets(Arc<RwLock<Redactor>>);

impl HistorySecrets {
    pub(crate) fn remember<'a>(&self, values: impl IntoIterator<Item = &'a str>) {
        let mut redactor = self.0.write().unwrap_or_else(|error| error.into_inner());
        for value in values {
            redactor.remember(value);
        }
    }

    pub(super) fn snapshot(&self) -> Redactor {
        self.0.read().unwrap_or_else(|error| error.into_inner()).clone()
    }

    pub(super) fn remember_process_env(&self) {
        let values = credential_variables().filter_map(|name| std::env::var(name).ok());
        self.remember(values.collect::<Vec<_>>().iter().map(String::as_str));
    }

    pub(crate) fn remember_agent_env(&self, env: &HashMap<String, String>) {
        self.remember(credential_variables().filter_map(|name| env.get(name).map(String::as_str)));
    }

    pub(crate) fn remember_mcp_credentials(&self, servers: &Map<String, Value>) {
        for server in servers.values() {
            if let Some(env) = server.get("env").and_then(Value::as_object) {
                self.remember(credential_variables().filter_map(|name| env.get(name)?.as_str()));
            }
            if let Some(headers) = server.get("headers").and_then(Value::as_object) {
                for (name, value) in headers {
                    if ["authorization", "proxy-authorization", "x-api-key"]
                        .iter()
                        .any(|header| name.eq_ignore_ascii_case(header))
                        && let Some(value) = value.as_str()
                    {
                        self.remember([value]);
                        if let Some((_, token)) = value.split_once(' ') {
                            self.remember([token]);
                        }
                    }
                }
            }
        }
    }
}

fn credential_variables() -> impl Iterator<Item = &'static str> {
    Kind::ALL.into_iter().flat_map(Kind::env_names).chain([
        "ANTHROPIC_API_KEY",
        "OPENAI_API_KEY",
        "XAI_API_KEY",
        "GEMINI_API_KEY",
        "GOOGLE_API_KEY",
    ])
}
