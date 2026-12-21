//! Which connected clients take a call that needs the person: a secret's prompt, the session's browser, a window
//! command ([`Capability`]). Each client's hello says which it provides (`"capabilities": ["secret"]`); a hello with
//! none (an older app) provides all of them, as before. Such a call goes to every client that provides it, and the
//! first answer wins, as before. It is a push marked with its capability ([`mark`]) on the same queue as every other
//! push, so it keeps its order with a run's end; a client that does not provide it never sends it on. With no client
//! that provides it, the call fails at once ([`crate::app_relay`]).

use std::sync::{Arc, Mutex, MutexGuard};

pub use nexus_workbench::app_socket::Capability;

/// A set of [`Capability`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Capabilities(u8);

impl Capabilities {
    pub const ALL: Capabilities = Capabilities(0b1111);

    fn bit(capability: Capability) -> u8 {
        1 << capability as u8
    }

    pub fn has(self, capability: Capability) -> bool {
        self.0 & Self::bit(capability) != 0
    }

    pub fn without(self, capability: Capability) -> Capabilities {
        Capabilities(self.0 & !Self::bit(capability))
    }

    /// What a hello declares: None (an older client) is all of them. A name this build does not know is left out.
    pub fn declared(names: Option<&[String]>) -> Capabilities {
        let Some(names) = names else {
            return Capabilities::ALL;
        };
        let bits = names
            .iter()
            .filter_map(|name| Capability::named(name))
            .fold(0, |bits, capability| bits | Self::bit(capability));
        Capabilities(bits)
    }
}

/// What a client provides: what its hello declares (`declared`). An older client that declares nothing provides all of
/// them, but `secret` only where it takes the service's secret requests (`service_files`, as before). A client that
/// may answer no call (`answers`: a client Gateway relays to a person's own server) provides none.
pub fn provided(declared: Option<&[String]>, service_files: bool, answers: bool) -> Capabilities {
    if !answers {
        return Capabilities::default();
    }
    let capabilities = Capabilities::declared(declared);
    if declared.is_none() && !service_files {
        return capabilities.without(Capability::Secret);
    }
    capabilities
}

/// The connected clients: an id each, and what it provides.
#[derive(Default)]
pub(crate) struct Routes {
    next: u64,
    clients: Vec<(u64, Capabilities)>,
}

impl Routes {
    /// Whether a connected client provides `capability`.
    pub(crate) fn provides(&self, capability: Capability) -> bool {
        self.clients.iter().any(|(_, provides)| provides.has(capability))
    }
}

pub(crate) fn lock(routes: &Mutex<Routes>) -> MutexGuard<'_, Routes> {
    routes.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A client's place in the routes, from its hello until it leaves (dropped).
pub struct Route {
    id: u64,
    provides: Capabilities,
    routes: Arc<Mutex<Routes>>,
}

impl Route {
    pub(crate) fn join(routes: &Arc<Mutex<Routes>>, provides: Capabilities) -> Route {
        let mut joined = lock(routes);
        joined.next += 1;
        let id = joined.next;
        joined.clients.push((id, provides));
        Route {
            id,
            provides,
            routes: routes.clone(),
        }
    }

    /// The push as this client sends it on: a marked push only when it provides its capability.
    pub fn deliverable<'a>(&self, push: &'a str) -> Option<&'a str> {
        match marked(push) {
            Some((capability, body)) => self.provides.has(capability).then_some(body),
            None => Some(push),
        }
    }
}

impl Drop for Route {
    fn drop(&mut self) {
        lock(&self.routes).clients.retain(|(id, _)| *id != self.id);
    }
}

/// A push for the clients that provide `capability` alone: `@<capability> <push>`. A push is JSON, which never starts
/// with `@`.
pub(crate) fn mark(capability: Capability, push: &str) -> String {
    format!("@{} {push}", capability.name())
}

/// The capability a marked push needs, and the push; None for a push to every client.
fn marked(push: &str) -> Option<(Capability, &str)> {
    let (name, body) = push.strip_prefix('@')?.split_once(' ')?;
    Some((Capability::named(name)?, body))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn an_older_hello_provides_everything_and_a_new_one_what_it_declares() {
        assert_eq!(provided(None, true, true), Capabilities::ALL);
        // On the app's own service, an older app takes secrets only if it said it writes the service's files.
        let older = provided(None, false, true);
        assert!(!older.has(Capability::Secret));
        assert!(older.has(Capability::Window) && older.has(Capability::Browser));
        let cli = provided(Some(&names(&["secret", "telepathy"])), false, true);
        assert!(cli.has(Capability::Secret));
        assert!(!cli.has(Capability::Window) && !cli.has(Capability::Browser) && !cli.has(Capability::Consent));
        assert_eq!(provided(Some(&[]), true, true), Capabilities::default());
        assert_eq!(provided(None, true, false), Capabilities::default());
    }

    #[test]
    fn a_capability_is_provided_while_a_client_that_declared_it_is_connected() {
        let routes = Arc::new(Mutex::new(Routes::default()));
        let provides = |capability| lock(&routes).provides(capability);
        assert!(!provides(Capability::Secret));
        let app = Route::join(&routes, Capabilities::declared(Some(&names(&["window"]))));
        let cli = Route::join(&routes, Capabilities::declared(Some(&names(&["secret"]))));
        assert!(provides(Capability::Secret) && provides(Capability::Window));
        assert!(!provides(Capability::Browser));
        drop(cli);
        assert!(!provides(Capability::Secret) && provides(Capability::Window));
        drop(app);
        assert!(!provides(Capability::Window));
    }

    #[test]
    fn a_marked_push_reaches_every_client_that_provides_it_and_no_other() {
        let routes = Arc::new(Mutex::new(Routes::default()));
        let app = Route::join(&routes, Capabilities::ALL);
        let cli = Route::join(&routes, Capabilities::declared(Some(&names(&["secret"]))));
        let sessions = Route::join(&routes, Capabilities::default());
        let body = r#"{"event":"e"}"#;
        let secret = mark(Capability::Secret, body);
        assert_eq!(app.deliverable(&secret), Some(body));
        assert_eq!(cli.deliverable(&secret), Some(body));
        assert_eq!(sessions.deliverable(&secret), None);
        let window = mark(Capability::Window, body);
        assert_eq!((app.deliverable(&window), cli.deliverable(&window)), (Some(body), None));
        // An unmarked push reaches everyone.
        assert_eq!(sessions.deliverable(body), Some(body));
    }
}
