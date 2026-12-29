//! A person's own agent programs (local ACP): the proposals waiting for their review, the approved list, and the
//! processes that run them. The desktop app uses it, and so does the engine on the person's own computer ([`service`]).
//!
//! A person approves the whole command before anything runs. Only a program on the person's own computer builds an
//! [`Adapter`]: a server's engine and a cloud machine's have none, so they keep refusing these agents.
//!
//! What differs between the programs comes in through [`Access`]: the account that is signed in, and which message box
//! the person typed in. The list's own files are [`nexus_desktop_core::local_acp`].

mod acp_proposals;
mod acp_runs;
pub(crate) mod service;

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use nexus_desktop_core::local_acp::Registry;

pub use acp_proposals::{
    AccountBinding, AcpProposalDecline, AcpProposalOrigin, AcpProposalReview, AcpProposalSave, AcpProposalSaveError,
    AcpProposalSavePreview, AcpProposalSurface, Adapter, startup_blocker,
};
pub use acp_runs::{AcpProfileStatus, AcpRunner, CustomSession, EXPIRED, NO_PROCESS, NewSession, Runs};

/// Whether what a caller was allowed to do still stands.
pub type Guard = Arc<dyn Fn() -> bool + Send + Sync>;

/// The signed-in account, as the program that runs the engine knows it.
pub trait Access: Send + Sync + 'static {
    /// Whether this is still the account that is signed in.
    fn current(&self) -> bool;

    /// Whether this sign-in still holds for the agents started on it: the current one, or the same person's sign-in to
    /// an organization they switched away from, which the program keeps while those agents go on. False, the
    /// default: an agent ends with the sign-in it started on.
    fn held(&self) -> bool {
        false
    }

    /// Take over `next`'s read of the account when both are current and belong to one sign-in. False: `next` is
    /// another sign-in, so the agents of this one end.
    fn renew(&mut self, next: &Self) -> bool;

    /// Run `action` with the message box whose messages the person types under this account in `scope`. None: there
    /// is none now, so no agent may propose anything.
    fn with_composer_authority<T>(&self, scope: &str, action: impl FnOnce(&str) -> T) -> Option<T>;
}

/// What an [`Adapter`] works on.
pub struct Setup {
    /// The folder of the engine's sessions. It names this installation.
    pub data: PathBuf,
    pub registry: Registry,
    /// Whether the managed policy allows these agents now.
    pub allowed: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Held for writing while the program switches accounts, so nothing is accepted for the account that leaves.
    pub account_switch: &'static RwLock<()>,
}
