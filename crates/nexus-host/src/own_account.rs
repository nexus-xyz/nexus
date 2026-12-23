//! The service's own sign-in ([`crate::local`]), for a service that runs with no app connected.
//!
//! The service is the app's binary, so it reads the sign-in the app saved, from the same place, through the source the
//! binary sets ([`crate::local::set_own_account`]). It then asks Gateway which organization that sign-in is for, and
//! takes the app's MCP servers and plan accounts with it, as an app's hello brings them.
//!
//! - **It only reads.** The credential stays in the app's store and in this process's memory: no second copy, no new
//!   format. So an older or a newer app finds its sign-in as it left it.
//! - **An app's word wins.** Once an app hands over a sign-in, the service never takes its own again. An app that
//!   connects to work signed out ends the service's own sign-in. A client that says nothing of a sign-in, such as the
//!   CLI, changes nothing.
//! - **Offline, it tries again** until it knows the organization or an app connects. A sign-in Gateway refuses is not
//!   tried again. While it tries, the service does not know its schedules, so with "Keep agents running" on it stays up
//!   ([`crate::lifetime`]).
//! - **A client waits for the first try**, for at most [`FIRST_TRY`]. A session started before the sign-in would belong
//!   to no organization, and its agent would not start.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use nexus_client::error::Error;
use serde_json::Value;
use tokio::sync::watch;
use zeroize::Zeroizing;

use crate::server::{Server, SignInBody};

/// The waits between two tries to reach Gateway.
const FIRST_WAIT: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 2_000 });
const LONGEST_WAIT: Duration = Duration::from_secs(60);

/// How long a client waits for the service's first try, well inside the client's own limit for the hello.
const FIRST_TRY: Duration = Duration::from_secs(5);

/// A saved sign-in. It has no `Debug`, so it cannot reach a log.
pub struct Saved {
    pub gateway: String,
    pub token: Zeroizing<String>,
}

/// How the app's binary gives the service its own sign-in. Both may read the OS's credential store, so they run on a
/// blocking thread.
pub trait Source: Send + Sync {
    /// The sign-in the app saved; None when the person is signed out.
    fn saved(&self) -> Option<Saved>;
    /// `saved` as the app's hello hands it over, for the organization Gateway named (`GET /v1/tenants/me`). None when
    /// this computer's policy does not allow that organization.
    fn sign_in(&self, saved: &Saved, org: &Org) -> Option<SignInBody>;
}

/// An organization, as Gateway names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Org {
    pub id: String,
    pub slug: Option<String>,
}

impl Org {
    fn from_tenant(answer: &Value) -> Option<Org> {
        let text = |name: &str| {
            answer["tenant"][name]
                .as_str()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(String::from)
        };
        let slug = text("slug");
        Some(Org {
            id: text("id").or_else(|| slug.clone())?,
            slug,
        })
    }

    /// The sessions' scope at `gateway`, as the app scopes them: the organization's slug, else its id.
    pub fn scope(&self, gateway: &str) -> String {
        format!("{gateway}|{}", self.slug.as_deref().unwrap_or(&self.id))
    }
}

/// Whose sign-in the service runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Holder {
    /// None yet: the service may take its own.
    #[default]
    Nobody,
    Service,
    App,
}

/// Decides between an app's sign-in and the service's own. Its lock is held while either one is applied.
#[derive(Default)]
pub struct OwnAccount {
    holder: Mutex<Holder>,
    trying: AtomicBool,
    /// Whether the first try to sign in has yet to end.
    first_try: watch::Sender<bool>,
}

impl OwnAccount {
    /// Applies an app's sign-in with `apply`.
    pub(crate) fn apply_from_app(&self, apply: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        let mut holder = self.holder.lock().unwrap_or_else(PoisonError::into_inner);
        apply()?;
        *holder = Holder::App;
        self.first_try_ended();
        Ok(())
    }

    /// An app connected signed out: `clear` ends the service's own sign-in, if it has one.
    pub(crate) fn app_signed_out(&self, clear: impl FnOnce()) {
        let mut holder = self.holder.lock().unwrap_or_else(PoisonError::into_inner);
        if *holder == Holder::Service {
            clear();
        }
        *holder = Holder::App;
        self.first_try_ended();
    }

    /// Applies the service's own sign-in with `apply`, unless an app came first.
    pub(crate) fn own(&self, apply: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        let mut holder = self.holder.lock().unwrap_or_else(PoisonError::into_inner);
        if *holder != Holder::Nobody {
            return Ok(());
        }
        apply()?;
        *holder = Holder::Service;
        Ok(())
    }

    /// The service will sign itself in. Called before it takes a client, so that no client comes before.
    pub(crate) fn begins(&self) {
        self.first_try.send_replace(true);
    }

    fn first_try_ended(&self) {
        self.first_try.send_replace(false);
    }

    /// Until the first try has ended, signed in or not, for at most [`FIRST_TRY`].
    pub(crate) async fn first_try(&self) {
        let mut first_try = self.first_try.subscribe();
        let _ = tokio::time::timeout(FIRST_TRY, first_try.wait_for(|on| !*on)).await;
    }

    /// Whether nobody signed the service in yet: its own sign-in may still be trying.
    pub(crate) fn waits(&self) -> bool {
        *self.holder.lock().unwrap_or_else(PoisonError::into_inner) == Holder::Nobody
    }

    /// Whether the service's own sign-in is under way: it may still wait for Gateway.
    pub(crate) fn trying(&self) -> bool {
        self.trying.load(Ordering::SeqCst)
    }

    /// Whether the service runs on its own sign-in.
    pub(crate) fn is_own(&self) -> bool {
        *self.holder.lock().unwrap_or_else(PoisonError::into_inner) == Holder::Service
    }
}

/// Signs the service in with its own sign-in, unless an app hands it one first.
pub(crate) async fn sign_in(server: Arc<Server>, source: Arc<dyn Source>) {
    let trying = |on| {
        if let Some(host) = &server.local {
            host.own_account().trying.store(on, Ordering::SeqCst);
        }
    };
    trying(true);
    if let Err(error) = try_sign_in(&server, source).await {
        eprintln!("nexus-host: the service's own sign-in: {error}");
    }
    trying(false);
    if let Some(host) = &server.local {
        host.own_account().first_try_ended();
    }
}

async fn try_sign_in(server: &Server, source: Arc<dyn Source>) -> Result<(), String> {
    let read = source.clone();
    let Some(saved) = blocking(move || read.saved()).await? else {
        return Ok(());
    };
    let Some(org) = organization(server, &saved).await? else {
        return Ok(());
    };
    let body = blocking(move || source.sign_in(&saved, &org)).await?;
    let body = body.ok_or("this computer's policy does not allow the organization it is for.")?;
    server.sign_in_own(&body)
}

/// Whether Gateway answered that the sign-in is no longer good, which no later try changes.
fn refused(error: &Error) -> bool {
    matches!(error, Error::Core(error) if matches!(error.status, 401 | 403))
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    nexus_task::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())
}

/// The organization `saved` is for. None once an app handed the service a sign-in.
async fn organization(server: &Server, saved: &Saved) -> Result<Option<Org>, String> {
    let client = nexus_client::Client::new(crate::gateway::client_options(
        &saved.gateway,
        Some(saved.token.to_string()),
    ));
    let mut wait = FIRST_WAIT;
    while server.local.as_ref().is_some_and(|host| host.own_account().waits()) {
        match client.get(nexus_client::account::TENANT).await {
            Ok(answer) => {
                let org = Org::from_tenant(&answer).ok_or("Gateway named no organization for it.")?;
                return Ok(Some(org));
            }
            Err(error) if refused(&error) => return Err("Gateway refused it. Sign in again in Nexus.".into()),
            Err(_) => {
                if let Some(host) = &server.local {
                    host.own_account().first_try_ended();
                }
                tokio::time::sleep(wait).await;
            }
        }
        wait = (wait * 2).min(LONGEST_WAIT);
    }
    Ok(None)
}

#[cfg(test)]
#[path = "own_account_tests.rs"]
mod tests;
