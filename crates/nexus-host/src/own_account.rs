//! The service's own sign-in ([`crate::local`]), for a service that runs with no app connected.
//!
//! The service is the app's binary, so it reads the sign-in the app saved, from the same place, through the source the
//! binary sets ([`crate::local::set_own_account`]). It then asks Gateway which organization that sign-in is for, and
//! takes the app's MCP servers and plan accounts with it, as an app's hello brings them.
//!
//! - **It only reads.** The credential stays in the app's store and in this process's memory: no second copy, no new
//!   format. So an older or a newer app finds its sign-in as it left it.
//! - **It remembers whose the sign-in is** ([`Memory`]). At its next start it takes Gateway's last answer for the same
//!   sign-in at once, so a person sees and uses their sessions with a slow network or none. Gateway is asked as before.
//!   A refusal ends the sign-in. Until the answer, nothing starts by itself: no cut turn, schedule or continue at a reset.
//! - **An app's word wins.** Once an app hands over a sign-in, the service never takes its own again. An app that
//!   connects to work signed out ends the service's own sign-in. A client that says nothing of a sign-in, such as the
//!   CLI, changes nothing.
//! - **Offline, it tries again** until Gateway answers or an app connects. A sign-in Gateway refuses is not
//!   tried again. While it tries, the service runs no schedule, so with "Keep agents running" on it stays up
//!   ([`crate::lifetime`]).
//! - **A client waits for the first try**, for at most [`FIRST_TRY`]. A session started before the sign-in would belong
//!   to no organization, and its agent would not start.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use nexus_client::error::Error;
use nexus_workbench::session_choice::sign_in_identity;
use serde::{Deserialize, Serialize};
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
    /// Gateway said that it does not know the token of `saved` ([`token_ended`]). Every other refusal can pass.
    fn ended(&self, _saved: &Saved) {}
    /// Whether this computer's policy lets the service keep whose the sign-in is ([`Memory`]).
    fn may_remember(&self) -> bool {
        true
    }
}

/// An organization, as Gateway names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

/// Which organization Gateway last named for the service's own sign-in, in a file only this person can read. The
/// answer belongs to one sign-in at one Gateway: another account, another organization and a new sign-in start with
/// none.
pub(crate) struct Memory {
    file: PathBuf,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Remembered {
    gateway: String,
    /// [`sign_in_identity`]: never the sign-in's token.
    sign_in: String,
    org: Org,
}

impl Memory {
    pub(crate) fn at(file: PathBuf) -> Memory {
        Memory { file }
    }

    fn org_of(&self, saved: &Saved) -> Option<Org> {
        let kept: Remembered = serde_json::from_slice(&std::fs::read(&self.file).ok()?).ok()?;
        (kept.gateway == saved.gateway && kept.sign_in == sign_in_identity(&saved.token)).then_some(kept.org)
    }

    /// A failed write only means that the next start waits for Gateway.
    fn keep(&self, saved: &Saved, org: &Org) {
        let kept = Remembered {
            gateway: saved.gateway.clone(),
            sign_in: sign_in_identity(&saved.token),
            org: org.clone(),
        };
        let written = serde_json::to_vec(&kept)
            .map_err(std::io::Error::other)
            .and_then(|bytes| nexus_client::config::write_private(&self.file, &bytes));
        if let Err(error) = written {
            eprintln!("nexus-host: {}: {error}", self.file.display());
        }
    }

    fn forget(&self) {
        if let Err(error) = std::fs::remove_file(&self.file)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("nexus-host: {}: {error}", self.file.display());
        }
    }
}

/// Whose sign-in the service runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Holder {
    /// None yet: the service may take its own.
    #[default]
    Nobody,
    /// The service, for the organization it remembers. Gateway has not answered yet.
    Remembered,
    Service,
    App,
}

impl Holder {
    /// Gateway's answer still decides on the service's own sign-in.
    fn waits(self) -> bool {
        matches!(self, Holder::Nobody | Holder::Remembered)
    }
}

/// Decides between an app's sign-in and the service's own. Its lock is held while either one is applied.
#[derive(Default)]
pub struct OwnAccount {
    holder: Mutex<Holder>,
    trying: AtomicBool,
    /// Whether the first try to sign in has yet to end.
    first_try: watch::Sender<bool>,
    /// The sign-in that the service keeps itself, where an app can ask it to.
    kept: std::sync::OnceLock<Arc<crate::kept_sign_in::KeptSignIn>>,
    /// The only Gateway it signs in to, when the app that started the service named one (`--gateway`).
    gateway: std::sync::OnceLock<String>,
    /// The person an app named with a sign-in, and that sign-in's identity.
    person: Mutex<Option<(String, String)>>,
}

/// Whether both addresses have the same scheme, host and port. An address that does not read is like no other.
pub(crate) fn same_origin(one: &str, other: &str) -> bool {
    let origin = |address: &str| {
        let url = url::Url::parse(address.trim()).ok()?;
        Some(url.origin()).filter(url::Origin::is_tuple)
    };
    origin(one).is_some_and(|one| origin(other) == Some(one))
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

    pub(crate) fn set_kept(&self, kept: Arc<crate::kept_sign_in::KeptSignIn>) {
        let _ = self.kept.set(kept);
    }

    pub(crate) fn set_gateway(&self, gateway: String) {
        let _ = self.gateway.set(gateway);
    }

    /// The Gateway the service was started with, when it signs in to no other.
    pub(crate) fn gateway(&self) -> Option<&str> {
        // Called as OnceLock::get: the desktop API inventory reads a method named get as a Gateway call.
        std::sync::OnceLock::get(&self.gateway).map(String::as_str)
    }

    /// `Err` says why the service does not sign in at `address`.
    pub(crate) fn check_gateway(&self, address: &str) -> Result<(), String> {
        match self.gateway() {
            Some(own) if !same_origin(own, address) => Err(format!(
                "This engine works with {own} only. Start it again to use another Gateway."
            )),
            _ => Ok(()),
        }
    }

    /// An app named the `person` of the sign-in with this `identity`.
    pub(crate) fn set_person(&self, identity: String, person: String) {
        *self.person.lock().unwrap_or_else(PoisonError::into_inner) = Some((identity, person));
    }

    /// Whether the sign-in with this `identity` is known to be `person`'s.
    pub(crate) fn is_persons(&self, identity: &str, person: &str) -> bool {
        let known = self.person.lock().unwrap_or_else(PoisonError::into_inner);
        known
            .as_ref()
            .is_some_and(|known| *known == (identity.to_owned(), person.to_owned()))
    }

    pub(crate) fn kept(&self) -> Option<&Arc<crate::kept_sign_in::KeptSignIn>> {
        // Called as OnceLock::get: the desktop API inventory reads a method named get as a Gateway call.
        std::sync::OnceLock::get(&self.kept)
    }

    /// An app signs the service out: `clear` ends the sign-in, whoever it came from.
    pub(crate) fn sign_out(&self, clear: impl FnOnce()) {
        let mut holder = self.holder.lock().unwrap_or_else(PoisonError::into_inner);
        clear();
        *holder = Holder::App;
        self.first_try_ended();
    }

    /// An app connected signed out: `clear` ends the service's own sign-in, if it has one.
    pub(crate) fn app_signed_out(&self, clear: impl FnOnce()) {
        let mut holder = self.holder.lock().unwrap_or_else(PoisonError::into_inner);
        if matches!(*holder, Holder::Remembered | Holder::Service) {
            clear();
        }
        *holder = Holder::App;
        self.first_try_ended();
    }

    /// Applies the service's own sign-in, as Gateway answered it, with `apply`, unless an app came first.
    pub(crate) fn own(&self, apply: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        let mut holder = self.holder.lock().unwrap_or_else(PoisonError::into_inner);
        if !holder.waits() {
            return Ok(());
        }
        apply()?;
        *holder = Holder::Service;
        Ok(())
    }

    /// Applies the service's own sign-in for the organization it remembers with `apply`, unless an app came first.
    pub(crate) fn remembered(&self, apply: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        let mut holder = self.holder.lock().unwrap_or_else(PoisonError::into_inner);
        if *holder != Holder::Nobody {
            return Ok(());
        }
        apply()?;
        *holder = Holder::Remembered;
        self.first_try_ended();
        Ok(())
    }

    /// Gateway refused the service's own sign-in: `clear` ends the remembered one, if it is in use.
    pub(crate) fn refused(&self, clear: impl FnOnce()) {
        let mut holder = self.holder.lock().unwrap_or_else(PoisonError::into_inner);
        if *holder == Holder::Remembered {
            clear();
            *holder = Holder::Nobody;
        }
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

    /// Whether the service's own sign-in still waits for Gateway's answer: no app signed the service in.
    pub(crate) fn waits(&self) -> bool {
        self.holder().waits()
    }

    /// Whether the service runs on a sign-in that Gateway has not answered for yet: nothing starts by itself.
    pub(crate) fn is_remembered(&self) -> bool {
        self.holder() == Holder::Remembered
    }

    fn holder(&self) -> Holder {
        *self.holder.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the service's own sign-in is under way: it may still wait for Gateway.
    pub(crate) fn trying(&self) -> bool {
        self.trying.load(Ordering::SeqCst)
    }

    /// Whether the service runs on its own sign-in.
    pub(crate) fn is_own(&self) -> bool {
        matches!(self.holder(), Holder::Remembered | Holder::Service)
    }
}

/// Signs the service in with its own sign-in, unless an app hands it one first.
pub(crate) async fn sign_in(server: Arc<Server>, source: Arc<dyn Source>, memory: Memory) {
    let trying = |on| {
        if let Some(host) = &server.local {
            host.own_account().trying.store(on, Ordering::SeqCst);
        }
    };
    trying(true);
    if let Err(error) = try_sign_in(&server, source, memory).await {
        eprintln!("nexus-host: the service's own sign-in: {error}");
    }
    trying(false);
    if let Some(host) = &server.local {
        host.own_account().first_try_ended();
    }
}

/// `saved` as an app would hand it over for `org`. None where the policy does not allow `org`.
async fn body_for(source: &Arc<dyn Source>, saved: &Arc<Saved>, org: &Org) -> Result<Option<SignInBody>, String> {
    let (source, saved, org) = (source.clone(), saved.clone(), org.clone());
    blocking(move || source.sign_in(&saved, &org)).await
}

async fn try_sign_in(server: &Server, source: Arc<dyn Source>, memory: Memory) -> Result<(), String> {
    let read = source.clone();
    let Some(saved) = blocking(move || read.saved()).await? else {
        return Ok(());
    };
    let saved = Arc::new(saved);
    if !source.may_remember() {
        memory.forget();
    }
    let memory = source.may_remember().then_some(memory);
    let known = memory.as_ref().and_then(|memory| memory.org_of(&saved));
    // With an organization that the policy no longer allows, the service waits for Gateway's answer.
    if let Some(org) = &known
        && let Some(body) = body_for(&source, &saved, org).await?
    {
        server.sign_in_remembered(&body)?;
    }
    let org = match organization(server, &saved, known.is_none()).await {
        Ok(Some(org)) => org,
        Ok(None) => return Ok(()),
        Err(Refused { ended, why }) => {
            if let Some(memory) = &memory {
                memory.forget();
            }
            server.remembered_is_refused();
            if ended {
                blocking(move || source.ended(&saved)).await?;
            }
            return Err(why);
        }
    };
    if let Some(memory) = &memory {
        memory.keep(&saved, &org);
    }
    if known.as_ref() == Some(&org) && server.runs_on_remembered() {
        return server.remembered_is_good();
    }
    match body_for(&source, &saved, &org).await? {
        Some(body) => server.sign_in_own(&body),
        None => {
            server.remembered_is_refused();
            Err("this computer's policy does not allow the organization it is for.".into())
        }
    }
}

/// Whether Gateway answered that the sign-in is no longer good, which no later try changes.
fn refused(error: &Error) -> bool {
    matches!(error, Error::Core(error) if matches!(error.status, 401 | 403))
}

/// Whether Gateway itself answered that the token signs no one in. A 401 without its code can come from something in
/// between, such as a proxy that asks for a sign-in of its own.
fn token_ended(error: &Error) -> bool {
    matches!(error, Error::Core(error) if error.status == 401 && error.code.as_deref() == Some("invalid_credential"))
}

/// Why the service cannot sign in with what is saved. `ended`: the sign-in itself is over.
struct Refused {
    ended: bool,
    why: String,
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    nexus_task::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())
}

/// The organization `saved` is for. None once an app handed the service a sign-in. `once`: it asks one time also then,
/// for the service to remember.
async fn organization(server: &Server, saved: &Saved, once: bool) -> Result<Option<Org>, Refused> {
    let client = nexus_client::Client::new(crate::gateway::client_options(
        &saved.gateway,
        Some(saved.token.to_string()),
    ));
    let mut wait = FIRST_WAIT;
    let mut once = once;
    while std::mem::take(&mut once) || server.local.as_ref().is_some_and(|host| host.own_account().waits()) {
        match client.get(nexus_client::account::TENANT).await {
            Ok(answer) => {
                let org = Org::from_tenant(&answer).ok_or_else(|| Refused {
                    ended: false,
                    why: "Gateway named no organization for it.".into(),
                })?;
                return Ok(Some(org));
            }
            Err(error) if refused(&error) => {
                return Err(Refused {
                    ended: token_ended(&error),
                    why: "Gateway refused it. Sign in again in Nexus.".into(),
                });
            }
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
