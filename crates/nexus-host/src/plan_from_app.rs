//! The Claude login of a cloud machine's session. Nexus keeps no Claude login: the person's own app has it, in their
//! browser or on their computer. The app hands it to the machine itself, sealed to a key that only this host can open, so
//! only the host reads it:
//!
//! - `host_plan_key` answers the key. Its private half never leaves this memory. It opens one login: after that the host
//!   makes another.
//! - `host_plan_login` takes the sealed login, while the host has none.
//!
//! The app learns the key from Nexus.
//!
//! The host keeps the login in memory only: no file, no log, no answer. So after each start of the machine it has none,
//! and a session waits until one of the person's apps gives it again. No other login and no other payer takes its place.
//! It goes at once when its person disconnects it, and when the session ends ([`FromApp::gone`]).
//!
//! Only a machine that Nexus marked for a plan login (`planLogin` in `cloud.json`) has a key or takes a login. The mark
//! names one session (`planLoginSession`), the one the machine was made for. That session's own agent and the linked
//! sessions it starts here run on the login. A session it starts on another machine has a mark of its own there.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use nexus_client::e2e::PlanLoginKey;
use nexus_workbench::event::SessionAgent;
use nexus_workbench::sign_in_wait::until_person_signs_in;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use tokio::sync::Notify;
use zeroize::Zeroizing;

use crate::cloud::CloudFile;

/// What the session says when no app gave the login in time.
pub const NO_APP: &str = "This session runs on your Claude plan, and only your own Nexus app has the sign-in. Open Nexus \
                          where you connected Claude, then send your message again. Nothing changed about who pays.";

const NOT_HERE: &str = "This machine takes no plan sign-in.";

/// The login the person's app gave this run of the host.
#[derive(Default)]
pub struct FromApp {
    /// The key for the next login.
    key: Mutex<Option<PlanLoginKey>>,
    token: Mutex<Option<Zeroizing<String>>>,
    came: Notify,
}

impl std::fmt::Debug for FromApp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FromApp([redacted])")
    }
}

/// The machine of the host whose folder is `dir`, when its session runs on a plan login. A person's own server, which
/// they paired, is never one. Both ways to a login ask here ([`crate::plan_login`]).
pub(crate) fn marked_file(dir: &Path) -> Option<CloudFile> {
    if dir.join(crate::files::PAIRED).exists() {
        return None;
    }
    CloudFile::load(&dir.join("cloud.json")).filter(|file| file.plan_login)
}

fn marked(dir: &Path) -> Option<String> {
    marked_file(dir).map(|file| file.machine_id)
}

/// Whether the host whose folder is `dir` waits for its person's app.
pub fn is_marked(dir: &Path) -> bool {
    marked(dir).is_some()
}

/// Names a token without holding it.
pub fn version(token: &str) -> String {
    let hash = Sha256::digest([b"nexus-plan-login-token\0", token.as_bytes()].concat());
    hash[..8].iter().map(|byte| format!("{byte:02x}")).collect()
}

impl FromApp {
    fn token(&self) -> MutexGuard<'_, Option<Zeroizing<String>>> {
        self.token.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn own_key(&self) -> MutexGuard<'_, Option<PlanLoginKey>> {
        self.key.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `host_plan_key`.
    pub fn key(&self, dir: &Path) -> Result<Value, String> {
        let machine = marked(dir).ok_or(NOT_HERE)?;
        let key = self.own_key().get_or_insert_with(PlanLoginKey::generate).public();
        Ok(json!({ "machine": machine, "key": URL_SAFE_NO_PAD.encode(key), "wanted": self.token().is_none() }))
    }

    /// `host_plan_login`. No error repeats what came. A login that comes while the host has one changes nothing: two apps
    /// can answer one wait.
    pub fn take(&self, dir: &Path, args: &Value) -> Result<(), String> {
        const UNREAD: &str = "This plan sign-in is not for this machine. Try again.";
        let machine = marked(dir).ok_or(NOT_HERE)?;
        let sealed = args.get("sealed").and_then(Value::as_str).ok_or(UNREAD)?;
        let sealed = URL_SAFE_NO_PAD.decode(sealed).map_err(|_| UNREAD)?;
        // Held to the end: one key opens one login.
        let mut key = self.own_key();
        if self.token().is_some() {
            return Ok(());
        }
        let opened = key
            .as_ref()
            .ok_or(UNREAD)?
            .open(&machine, &sealed)
            .map_err(|_| UNREAD)?;
        let token = std::str::from_utf8(&opened).map_err(|_| UNREAD)?;
        if !nexus_credentials::plan_sign_in::looks_like_setup_token(token) || token.trim() != token {
            return Err("That is not a Claude plan sign-in.".into());
        }
        *self.token() = Some(Zeroizing::new(token.to_string()));
        *key = None;
        self.came.notify_waiters();
        Ok(())
    }

    /// The login, once an app gave it. After `limit` the session asks its person for it, and one that cannot ask is told
    /// [`NO_APP`].
    pub async fn wait(&self, limit: Duration) -> Result<Zeroizing<String>, String> {
        let given = async {
            loop {
                let came = self.came.notified();
                tokio::pin!(came);
                // Before the look, so a login that comes between the two wakes this.
                came.as_mut().enable();
                if let Some(token) = self.token().clone() {
                    return token;
                }
                came.await;
            }
        };
        until_person_signs_in(SessionAgent::Claude, limit, limit, given)
            .await
            .ok_or_else(|| NO_APP.into())
    }

    /// Anthropic refused the token `refused` names: an app gives one again.
    pub fn forget(&self, refused: &str) {
        let mut token = self.token();
        if token.as_ref().is_some_and(|token| version(token) == refused) {
            *token = None;
        }
    }

    /// The login's person disconnected it, or the session ended. What was sealed for this host before opens nothing now.
    pub fn gone(&self) {
        let mut key = self.own_key();
        *self.token() = None;
        *key = None;
    }
}

#[cfg(test)]
#[path = "plan_from_app_tests.rs"]
mod tests;
