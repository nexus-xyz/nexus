//! Select the same owner for the title bar and its revoke actions.
use super::*;
use nexus_desktop_mcp::secret_request::{Shell, emit};
use nexus_workbench::secret_files::{self, Active, Revoke};

impl CodeRunner {
    fn grant_remote(&self, machine: Option<&str>) -> Result<Option<nexus_remote::machine::Remote>, String> {
        if let Some(machine) = machine {
            return crate::machines::get().remote(machine).map(Some);
        }
        Ok(self
            .api
            .remote()
            .filter(|r| crate::secret_request::service_writes(&r.status()))
            .cloned())
    }

    pub fn active_secrets(&self, machine: Option<&str>, thread: &str) -> Vec<Active> {
        match self.grant_remote(machine) {
            Ok(Some(remote)) => remote.active_secrets(thread),
            Ok(None) => {
                let Some(identity) = self.host.session_choice_identity() else {
                    return vec![];
                };
                self.secrets
                    .secrets()
                    .map(|s| {
                        s.grants()
                            .snapshot(&self.host.scope(), &identity)
                            .into_iter()
                            .filter(|row| row.thread == thread)
                            .collect()
                    })
                    .unwrap_or_default()
            }
            Err(_) => vec![],
        }
    }

    pub fn revoke_secrets(
        &self,
        machine: Option<&str>,
        request: Revoke,
    ) -> futures::channel::oneshot::Receiver<Result<(), String>> {
        let (send, receive) = futures::channel::oneshot::channel();
        let remote = self.grant_remote(machine);
        let secrets = self.secrets.clone();
        let host = self.host.clone();
        self.runtime.spawn(async move {
            let result = match remote {
                Ok(Some(remote)) => remote
                    .call(secret_files::REVOKE, serde_json::json!(request))
                    .await
                    .map(|_| ()),
                Ok(None) => {
                    let result = match (secrets.secrets(), host.session_choice_identity()) {
                        (Some(s), Some(identity)) => s.grants().revoke(&host.scope(), &identity, &request),
                        _ => Err("Secret controls are unavailable.".into()),
                    };
                    emit(&secrets);
                    result
                }
                Err(error) => Err(error),
            };
            let _ = send.send(result);
        });
        receive
    }
}
