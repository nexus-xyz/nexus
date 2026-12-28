//! The prompts waiting for the person, and the clients the person turned down.
//!
//! - Consent prompts (a client asks for access) and confirmations (one call to allow) have separate caps: at most
//!   [`MAX_PENDING`] consent prompts at once, one from each client; and one confirmation from each client. So one client
//!   cannot keep another's prompt from showing.
//! - A confirmation's Allow counts only [`ALLOW_DELAY`] after it shows, so a key or click meant for something else
//!   cannot allow it.
//! - Each denial, or prompt left unanswered, makes its client wait longer before it may ask again ([`Prompts::strike`]).

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};

use super::ConsentRequest;
use super::grants::Scope;

/// At most this many consent prompts wait at once, so a client cannot bury the app in them.
pub const MAX_PENDING: usize = 3;
/// How long a confirmation shows before its Allow counts.
pub const ALLOW_DELAY: Duration = Duration::from_secs(1);
/// How long a client waits after its first denial. Each further denial doubles it, up to [`MAX_BACKOFF`].
pub const BACKOFF: Duration = Duration::from_secs(5);
/// The longest a client waits between prompts.
pub const MAX_BACKOFF: Duration = Duration::from_secs(600);

/// A prompt that shows, where its answer goes, and since when it shows.
struct Prompt {
    request: ConsentRequest,
    reply: mpsc::Sender<Option<Scope>>,
    shown: Instant,
}

/// A client's denials in a row, and until when it may not ask again.
#[derive(Default)]
struct Strikes {
    denials: u32,
    until: Option<Instant>,
}

/// Why a prompt did not show.
#[derive(Debug, PartialEq)]
pub enum Refused {
    /// Another prompt of its kind waits: from this client, or too many consent prompts.
    Busy,
    /// The person turned this client down lately: it may ask again after this long.
    BackedOff(Duration),
}

pub struct Prompts {
    waiting: Mutex<HashMap<String, Prompt>>,
    strikes: Mutex<HashMap<String, Strikes>>,
    pub(super) allow_delay: Duration,
    pub(super) backoff: Duration,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Default for Prompts {
    fn default() -> Prompts {
        Prompts {
            waiting: Mutex::default(),
            strikes: Mutex::default(),
            allow_delay: ALLOW_DELAY,
            backoff: BACKOFF,
        }
    }
}

impl Prompts {
    /// The prompts that show, oldest first.
    pub fn pending(&self) -> Vec<ConsentRequest> {
        let waiting = lock(&self.waiting);
        let mut shown: Vec<&Prompt> = waiting.values().collect();
        shown.sort_by_key(|prompt| prompt.shown);
        shown.into_iter().map(|prompt| prompt.request.clone()).collect()
    }

    /// Shows `request`; its answer comes on the receiver. Refused while its client waits out a backoff, or while another
    /// prompt of its kind waits ([`Refused::Busy`]).
    pub fn open(&self, request: &ConsentRequest) -> Result<mpsc::Receiver<Option<Scope>>, Refused> {
        if let Some(left) = self.backed_off(&request.client) {
            return Err(Refused::BackedOff(left));
        }
        let mut waiting = lock(&self.waiting);
        let confirming = request.action.is_some();
        let mut same_kind = waiting
            .values()
            .filter(|prompt| prompt.request.action.is_some() == confirming);
        let busy = if confirming {
            same_kind.any(|prompt| prompt.request.client == request.client)
        } else {
            let others: Vec<&Prompt> = same_kind.collect();
            others.len() >= MAX_PENDING || others.iter().any(|prompt| prompt.request.client == request.client)
        };
        if busy {
            return Err(Refused::Busy);
        }
        let (reply, answer) = mpsc::channel();
        waiting.insert(
            request.id.clone(),
            Prompt {
                request: request.clone(),
                reply,
                shown: Instant::now(),
            },
        );
        Ok(answer)
    }

    /// The prompt `id` no longer shows: answered, or nobody answered in time.
    pub fn close(&self, id: &str) {
        lock(&self.waiting).remove(id);
    }

    /// The person's answer to prompt `id`: a scope approves (never wider than the one asked for), None denies. False
    /// when no such prompt shows, and for an Allow of a confirmation that shows for less than the allow delay: it keeps
    /// showing.
    pub fn answer(&self, id: &str, scope: Option<Scope>) -> bool {
        let mut waiting = lock(&self.waiting);
        let early = waiting.get(id).is_some_and(|prompt| {
            scope.is_some() && prompt.request.action.is_some() && prompt.shown.elapsed() < self.allow_delay
        });
        if early {
            return false;
        }
        let Some(prompt) = waiting.remove(id) else {
            return false;
        };
        let scope = scope.map(|scope| {
            if prompt.request.scope == Scope::Read {
                Scope::Read
            } else {
                scope
            }
        });
        prompt.reply.send(scope).is_ok()
    }

    /// Denies every prompt: outside access was turned off.
    pub fn deny_all(&self) {
        for (_, prompt) in lock(&self.waiting).drain() {
            let _ = prompt.reply.send(None);
        }
    }

    /// How long `client` must still wait before it may ask again. None: it may ask now.
    pub fn backed_off(&self, client: &str) -> Option<Duration> {
        let until = lock(&self.strikes).get(client)?.until?;
        until
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
    }

    /// The person denied `client`'s prompt, or nobody answered it: it waits [`BACKOFF`] doubled for each denial in a
    /// row before it may ask again. The answer is the denials in a row so far.
    pub fn strike(&self, client: &str) -> u32 {
        let mut strikes = lock(&self.strikes);
        let strike = strikes.entry(client.to_string()).or_default();
        strike.denials = strike.denials.saturating_add(1);
        let doubled = self
            .backoff
            .saturating_mul(1u32 << strike.denials.saturating_sub(1).min(16));
        strike.until = Some(Instant::now() + doubled.min(MAX_BACKOFF));
        strike.denials
    }

    /// The person allowed `client`, or resumed it in Settings: its denials start over.
    pub fn forgive(&self, client: &str) {
        lock(&self.strikes).remove(client);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(id: &str, client: &str, confirming: bool) -> ConsentRequest {
        ConsentRequest {
            id: id.into(),
            client: client.into(),
            scope: Scope::Act,
            at: 0,
            from_session: false,
            action: confirming.then(|| "stop a session".into()),
            details: Vec::new(),
            process: None,
        }
    }

    /// Consent prompts cannot keep a confirmation from showing, nor can one client's confirmation keep another's.
    #[test]
    fn each_kind_and_each_client_has_its_own_cap() {
        let prompts = Prompts::default();
        for n in 0..MAX_PENDING {
            assert!(
                prompts
                    .open(&request(&format!("c{n}"), &format!("asker{n}"), false))
                    .is_ok()
            );
        }
        assert_eq!(
            prompts.open(&request("c9", "one more", false)).err(),
            Some(Refused::Busy)
        );
        assert!(prompts.open(&request("a1", "nexus CLI", true)).is_ok());
        assert!(prompts.open(&request("b1", "a script", true)).is_ok());
        assert_eq!(
            prompts.open(&request("a2", "nexus CLI", true)).err(),
            Some(Refused::Busy)
        );
        prompts.close("a1");
        assert!(prompts.open(&request("a3", "nexus CLI", true)).is_ok());
    }

    /// An Allow in the first moment after a confirmation shows does nothing; a Deny counts at once.
    #[test]
    fn allow_counts_only_after_the_delay() {
        let prompts = Prompts {
            allow_delay: Duration::from_millis(80),
            ..Prompts::default()
        };
        let answer = prompts.open(&request("a", "nexus CLI", true)).expect("shown");
        assert!(!prompts.answer("a", Some(Scope::Act)));
        assert_eq!(prompts.pending().len(), 1);
        std::thread::sleep(Duration::from_millis(100));
        assert!(prompts.answer("a", Some(Scope::Act)));
        assert_eq!(answer.recv().expect("answered"), Some(Scope::Act));

        let answer = prompts.open(&request("b", "nexus CLI", true)).expect("shown");
        assert!(prompts.answer("b", None));
        assert_eq!(answer.recv().expect("answered"), None);
        // A consent prompt has no delay: it grants nothing that runs by itself.
        let answer = prompts.open(&request("c", "a script", false)).expect("shown");
        assert!(prompts.answer("c", Some(Scope::Act)));
        assert_eq!(answer.recv().expect("answered"), Some(Scope::Act));
    }

    /// Each denial in a row doubles the wait, up to the cap; an Allow starts over.
    #[test]
    fn each_denial_doubles_the_wait_and_an_allow_forgives() {
        let prompts = Prompts {
            backoff: Duration::from_secs(10),
            ..Prompts::default()
        };
        assert_eq!(prompts.backed_off("nexus CLI"), None);
        assert_eq!(prompts.strike("nexus CLI"), 1);
        let first = prompts.backed_off("nexus CLI").expect("waits");
        assert!(
            first > Duration::from_secs(9) && first <= Duration::from_secs(10),
            "{first:?}"
        );
        assert_eq!(prompts.strike("nexus CLI"), 2);
        let second = prompts.backed_off("nexus CLI").expect("waits");
        assert!(second > Duration::from_secs(19), "{second:?}");
        assert!(matches!(
            prompts.open(&request("a", "nexus CLI", true)),
            Err(Refused::BackedOff(_))
        ));
        assert!(prompts.open(&request("b", "a script", true)).is_ok());
        for _ in 0..20 {
            prompts.strike("nexus CLI");
        }
        assert!(prompts.backed_off("nexus CLI").expect("waits") <= MAX_BACKOFF);
        prompts.forgive("nexus CLI");
        assert_eq!(prompts.backed_off("nexus CLI"), None);
        assert_eq!(prompts.strike("nexus CLI"), 1);
    }
}
