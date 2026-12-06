//! The computer's side of the device link (`session_sync/LINK.md`): the phone controls this computer over one end-to-end
//! encrypted link, and Gateway keeps sign-in, trust, pairing and the encrypted history.
//!
//! - [`Api::run_device_link_until_shutdown`]: the link host of a computer that answers requests (the desktop app, its
//!   service, `nexus-host`, `nexus devices serve`). One per computer on the machine, by a lock in the store's `link/`
//!   folder.
//! - [`Workbench::run_thread_link`]: one `nexus claude` or `nexus codex` run. It attaches to its computer's link host
//!   and answers its own thread's commands and watches, or hosts the link itself when no host runs.
//! - [`legacy_mailbox`]: whether the mailbox loops run beside the link.
//!
//! A `request` runs through the mailbox's request code (`computer/link_request.rs`), a `command` through the control
//! loop's checks (`Workbench::control_direct`), a `watch` reads the local store. Nothing per message reaches Gateway.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::Workbench;

mod host;
mod peer;
mod run;
mod watch;

/// The folder beside a store that holds its link host's lock and socket.
pub const LINK_DIR: &str = "link";
/// The direct listener's port, in `link_settings`.
const PORT_KEY: &str = "direct_port";

/// The mailbox switch (`NEXUS_LEGACY_MAILBOX`): on unless it says `0`, `false`, `no` or `off`.
pub fn legacy_mailbox(env: &dyn Fn(&str) -> Option<String>) -> bool {
    !env("NEXUS_LEGACY_MAILBOX")
        .is_some_and(|value| matches!(value.trim().to_ascii_lowercase().as_str(), "0" | "false" | "no" | "off"))
}

/// Whether a link host runs for the store at `store`: another process holds the lock in its `link/` folder.
pub fn host_running(store: &std::path::Path) -> bool {
    store
        .parent()
        .is_some_and(|dir| nexus_link::local::held(&dir.join(LINK_DIR)))
}

impl Workbench {
    /// Whether the mailbox loops run beside the link ([`crate::Config::legacy_mailbox`]).
    pub fn legacy_mailbox(&self) -> bool {
        self.inner
            .config
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .legacy_mailbox
    }

    /// The link folder of this store: `link/` beside its file. None for a store in memory.
    pub fn link_dir(&self) -> Option<PathBuf> {
        let file = self.store().file()?;
        Some(file.parent()?.join(LINK_DIR))
    }

    /// When each phone was last linked here, for the account signed in now: the Devices page's "last seen".
    pub fn linked_phones(&self) -> HashMap<String, i64> {
        let Some(backend) = self.inner.host.session_sync() else {
            return HashMap::new();
        };
        self.store().link_phones(backend.identity()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mailbox_stays_on_unless_switched_off() {
        let with = |value: Option<&str>| legacy_mailbox(&|_| value.map(String::from));
        assert!(with(None));
        assert!(with(Some("1")));
        assert!(with(Some("")));
        for off in ["0", "false", " Off ", "no"] {
            assert!(!with(Some(off)), "{off}");
        }
    }
}
