//! When the app's own service ([`crate::local`]) stays up, and when it stops by itself.
//!
//! - It stays while a client is connected or work holds the lease ([`nexus_workbench::lease`]): a running session, a
//!   question that waits for the person, a queued message.
//! - With "Keep agents running" on, it also stays for work that starts at a time, for a pull request an agent or the
//!   person asked it to watch ([`crate::pull_watch`]), and while its own sign-in still tries ([`stays`]). Else it stops
//!   after [`crate::local::Options::idle_exit`].
//! - With the switch off, it stops [`LEFT_ALONE`] after its last client left. While session sync or today's Remote
//!   control is on, it keeps the longer wait, so a phone can still reach it.
//!
//! [`crate::local::exit_when_idle`] asks these rules on each look.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use nexus_workbench::lease::Reserve;

use crate::server::Server;

/// How long a service with the switch off waits with no client: time for the app that started it to connect, and for
/// a dropped connection to come back.
pub const LEFT_ALONE: Duration = Duration::from_secs(30);

/// Reads "Keep agents running" now.
pub type KeepRunning = Arc<dyn Fn() -> bool + Send + Sync>;

static KEEP_RUNNING: OnceLock<KeepRunning> = OnceLock::new();

/// Sets how the service reads "Keep agents running", once, before [`crate::local::main`]. Without it, the switch
/// counts as on.
pub fn set_keep_running(read: KeepRunning) {
    let _ = KEEP_RUNNING.set(read);
}

fn keep_running() -> bool {
    // Called as OnceLock::get: the desktop API inventory reads a method named get as a Gateway call.
    OnceLock::get(&KEEP_RUNNING).is_none_or(|read| read())
}

/// Whether the service stays up with no client and nothing busy. Until its own sign-in is done, the service does not
/// know its schedules, so one that started offline waits for the network.
pub(crate) fn stays(server: &Server) -> bool {
    let signs_in = || server.local.as_ref().is_some_and(|host| host.own_account().trying());
    let watches = || {
        let host = server.local.as_ref();
        host.and_then(|host| host.pull_watch())
            .is_some_and(|watch| watch.armed())
    };
    keep_running() && (server.api.workbench().awaits_a_time() || signs_in() || watches())
}

/// How long the service waits with no client and nothing busy before it stops. `idle_exit`: the wait with the switch
/// on.
pub(crate) fn wait(server: &Server, idle_exit: Duration) -> Duration {
    let syncs = server.local.as_ref().is_some_and(|host| host.local_sync().on());
    if keep_running() || syncs {
        idle_exit
    } else {
        idle_exit.min(LEFT_ALONE)
    }
}

/// Closes the sessions to new turns for the stop. False when work came in since the last look: the service stays.
pub(crate) fn close(server: &Server) -> bool {
    server.api.workbench().reserve(Reserve::Sleep).is_ok()
}

#[cfg(test)]
#[path = "lifetime_tests.rs"]
mod tests;
