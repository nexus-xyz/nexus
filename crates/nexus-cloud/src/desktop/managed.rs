//! Machines a bot runs on. Gateway lists them with `managedBy` (`bot_conversation`, `bot_worker`): a custom bot's
//! conversation machine, or a worker it started. The person's plan credential reaches such a machine only over SSH,
//! from the bot's one-time sign-in, never through Gateway.
//!
//! So this app never connects to one in the ordinary way. A sync that finds one saves it and leaves it alone, a start
//! does not resume it, a wake does not connect it, and its link refuses to open. A connect reads Gateway's own view of
//! the machine before it asks for SSH access, and stops there on a bot's machine; one that learns it later stops
//! before it installs a host. Only Gateway replaces a bot's host: an update refuses. Every call that would send the person's setup (`host_provision`) through Gateway
//! asks [`Inner::may_send_credentials`] first.

use super::*;

/// What a managed machine's refused connect says.
pub(super) const MANAGED: &str = "A bot runs on this machine. Nexus signs it in over SSH only, from the bot's sign-in.";

impl Inner {
    /// Machine `id` is a bot's: Gateway's machine list marks it
    /// ([`super::gateway::GatewayMachine::managed_by`]), or a bot's sign-in named it.
    pub(super) fn managed(&self, id: &str) -> bool {
        self.bot_sign_ins.named(id)
            || self
                .setting(id)
                .and_then(|setting| setting.cloud)
                .is_some_and(|cloud| cloud.managed_by.is_some())
    }

    /// Saves machine `id` as a bot's (`by`: Gateway's `managedBy`), as a sync that lists it does.
    pub(super) fn mark_managed(&self, id: &str, by: &str) {
        self.update_cloud(id, |cloud| cloud.managed_by = Some(by.to_string()));
    }

    /// The person's setup may go to machine `id` through Gateway: never to a bot's machine.
    pub(super) fn may_send_credentials(&self, id: &str) -> bool {
        !self.managed(id)
    }

    /// Machine `id` turned out to be a bot's: a link this app opened to it before it knew closes.
    pub(super) fn let_go(&self, id: &str) {
        if let Some(remote) = self.live_get(id).and_then(|live| live.remote.lock().ok()?.take()) {
            remote.close();
        }
    }
}
