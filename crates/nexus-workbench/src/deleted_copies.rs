//! Deletes Gateway's copy of a session the person deleted here, while session sync is off: with it on, its own worker
//! does. A copy can be there from when sync was on. This sends each waiting deletion
//! ([`crate::store::deleted_copies`]) at start and after a delete, then forgets it. It uploads nothing and needs no
//! key: the person's sign-in alone asks.
//!
//! To send only the person's own, it learns whose each sign-in is, once per sign-in. `linked::messages` reads that too:
//! a stopped session stays reachable after the same person signs in again. [`crate::work_owner`] reads it too: a person's
//! own work goes on after they sign in again.

use std::time::Duration;

use nexus_client::{Client, Error};

use crate::store::deleted_copies::{Copy, Waiting};
use crate::{Result, Workbench};

/// How often the store is read for a deletion or a sign-in no one announced. With none waiting and the sign-in known,
/// Gateway is not asked.
const CHECK: Duration = Duration::from_secs(60);
/// The wait after a pass that left a deletion unsent. Each one doubles it, up to [`LONGEST_WAIT`].
const FIRST_WAIT: Duration = Duration::from_secs(5);
const LONGEST_WAIT: Duration = Duration::from_secs(15 * 60);
/// The longest wait while nobody knows whose the sign-in is.
const NAME_WAIT: Duration = Duration::from_secs(20);
/// How long one call may take, its retries included.
const CALL_LIMIT: Duration = Duration::from_secs(20);
/// A sign-in and its organization change one after the other: a pass uses them once they stood this long.
const SETTLED: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 2 });

/// Who the sign-ins are.
#[derive(Default)]
pub(crate) struct SignIns {
    /// A sign-in changed, or a deletion waits.
    pub(crate) changed: tokio::sync::Notify,
    /// The last sign-in that Gateway named, and who it is ([`Workbench::viewer`]).
    pub(crate) viewer: std::sync::Mutex<Option<(String, crate::session_owner::Viewer)>>,
}

/// What a pass left.
#[derive(Debug, PartialEq, Eq)]
enum Left {
    Nothing,
    /// A deletion waits: Gateway was not reached or refused it, or it is another person's.
    Waiting,
}

/// What Gateway said to one deletion.
enum Said {
    /// It is gone, now or already.
    Gone,
    /// Not this one: the others may still go.
    Refused(String),
    /// Nothing gets through now.
    Unavailable(String),
}

fn wait_after(failures: u32) -> Duration {
    FIRST_WAIT.saturating_mul(1 << failures.min(10)).min(LONGEST_WAIT)
}

fn said(answer: std::result::Result<nexus_client::Result<serde_json::Value>, tokio::time::error::Elapsed>) -> Said {
    match answer {
        Err(_) => Said::Unavailable("Gateway did not answer in time".into()),
        Ok(Ok(_)) => Said::Gone,
        Ok(Err(Error::Core(error))) => match error.status {
            // 410: Gateway keeps the deletion.
            404 | 410 => Said::Gone,
            401 | 408 | 429 | 500.. => Said::Unavailable(format!("Gateway answered {}", error.status)),
            // A Gateway from before it took a person's token here answers 400: the deletion waits for its update.
            status => Said::Refused(format!("Gateway answered {status}")),
        },
        Ok(Err(Error::Transport(_))) => Said::Unavailable("Gateway is unreachable".into()),
    }
}

/// The person `client` signs in, by their id in Gateway. None for a credential that is no person's.
async fn person(client: &Client) -> Result<Option<String>> {
    let whoami = tokio::time::timeout(CALL_LIMIT, client.get(nexus_client::devices::WHOAMI))
        .await
        .map_err(|_| "Gateway did not answer in time")?
        .map_err(|error| error.to_string())?;
    let text = |name: &str| whoami.get(name).and_then(serde_json::Value::as_str);
    Ok((text("kind") == Some("person"))
        .then(|| text("userId"))
        .flatten()
        .filter(|id| !id.is_empty())
        .map(String::from))
}

impl Workbench {
    /// Sends the waiting deletions until shutdown. A host runs this once after it opens its workbench.
    pub async fn delete_copies_until_shutdown(&self) {
        let mut stop = self.inner.session_sync_stop.subscribe();
        let mut failures = 0;
        loop {
            let pass = async {
                let wait = match self.delete_copies_once().await {
                    Left::Nothing => {
                        failures = 0;
                        CHECK
                    }
                    Left::Waiting => {
                        failures += 1;
                        // The person's sessions are hidden until Gateway has named them.
                        let longest = if self.person_unknown() { NAME_WAIT } else { LONGEST_WAIT };
                        wait_after(failures - 1).min(longest)
                    }
                };
                tokio::select! {
                    () = tokio::time::sleep(wait) => {}
                    () = self.inner.deleted_copies.changed.notified() => {}
                }
            };
            tokio::select! {
                _ = stop.wait_for(|stopped| *stopped) => return,
                () = pass => {}
            }
        }
    }

    /// The sign-in's client and the organization's scope now. None while signed out.
    fn copies_account(&self) -> Option<(Client, String)> {
        Some((self.inner.host.bots_gateway()?, self.config().scope))
    }

    /// Whether `client` and `scope` are still the sign-in and organization of this computer.
    fn copies_account_is(&self, client: &Client, scope: &str) -> bool {
        self.copies_account()
            .is_some_and(|(now, now_scope)| now.options().api_key == client.options().api_key && now_scope == scope)
    }

    /// The person `client` signs in, asked of Gateway once per sign-in and kept.
    async fn sign_in_person(&self, client: &Client) -> Result<Option<String>> {
        let Some(token) = client.options().api_key.as_deref() else {
            return Ok(None);
        };
        let identity = crate::session_choice::sign_in_identity(token);
        let known = self.reader().sign_in_person(&identity)?;
        let person = match known {
            Some(known) => known,
            None => {
                let person = person(client).await?;
                self.store().set_sign_in_person(&identity, person.as_deref())?;
                // The person's named sessions show from now on.
                self.inner.host.moved(crate::session_feed::Moved::Every);
                person
            }
        };
        self.person_named(&identity);
        Ok(person)
    }

    /// One pass: learns whose the sign-in is, then sends each waiting deletion of that person once.
    async fn delete_copies_once(&self) -> Left {
        if !self.persistent() {
            return Left::Nothing;
        }
        let Some((client, scope)) = self.copies_account() else {
            return Left::Nothing;
        };
        let Ok(person) = self.sign_in_person(&client).await else {
            return Left::Waiting;
        };
        // Session sync sends them itself, with its own checks, while it runs.
        if self.inner.host.session_sync().is_some() {
            return Left::Nothing;
        }
        let waiting = match self.store().deleted_copies(&scope) {
            Ok(waiting) if waiting.is_empty() => return Left::Nothing,
            Ok(waiting) => waiting,
            Err(error) => {
                eprintln!("nexus-workbench: deleted sessions: {error}");
                return Left::Waiting;
            }
        };
        tokio::time::sleep(SETTLED).await;
        let Some(person) = person else {
            return Left::Waiting;
        };
        let mut left = Left::Nothing;
        for one in waiting {
            // Another person's deletion waits for them: only they may ask.
            if one.owner != person {
                left = Left::Waiting;
                continue;
            }
            // Under another organization Gateway would answer 404 for a copy it still holds.
            if !self.copies_account_is(&client, &scope) {
                return Left::Waiting;
            }
            match self.delete_copy(&client, &one).await {
                Said::Gone => {
                    if let Err(error) = self.store().copy_deleted(&scope, &one) {
                        eprintln!("nexus-workbench: deleted sessions: {error}");
                        left = Left::Waiting;
                    }
                }
                Said::Refused(why) => {
                    eprintln!("nexus-workbench: a deleted session's copy stays in Gateway for now: {why}");
                    left = Left::Waiting;
                }
                Said::Unavailable(why) => {
                    eprintln!("nexus-workbench: deleted sessions' copies stay in Gateway for now: {why}");
                    return Left::Waiting;
                }
            }
        }
        left
    }

    async fn delete_copy(&self, client: &Client, waiting: &Waiting) -> Said {
        let path = match &waiting.copy {
            Copy::Sealed(id) => format!("/v1/threads/{id}"),
            Copy::Served(id) => match self.store().computer_id() {
                Ok(computer) => format!("/v1/computers/{computer}/sessions/{id}"),
                Err(error) => return Said::Refused(error),
            },
        };
        said(tokio::time::timeout(CALL_LIMIT, client.delete(&path)).await)
    }
}

#[cfg(test)]
#[path = "deleted_copies_tests.rs"]
mod tests;
