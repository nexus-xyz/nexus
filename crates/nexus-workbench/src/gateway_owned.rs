//! Who may change a session Gateway owns (`bot_turns`): a bot's one long conversation, where Gateway is the only
//! writer.
//!
//! - A call comes from Gateway's own stream ([`Origin::Gateway`]: a relay stream Gateway opened with
//!   `role: "gateway"`) or from a client ([`Origin::Client`]: an app, local or relayed). The host says which with
//!   [`scoped`]; in-host work runs with no origin.
//! - [`Workbench::admit_call`] refuses a client's call that names a Gateway-owned session anywhere in its arguments,
//!   unless the call only reads it or answers its agent ([`OPEN`]). It matches every string in the arguments, not
//!   known keys, so a command it does not know is refused rather than let through.
//! - Below that, every send meets [`Workbench::admit_send`]: on a Gateway-owned session only Gateway's own stream,
//!   the session's creation and the host's own resume start a turn, and a send never joins the running turn.
//!
//! A host with no Gateway-owned session pays one empty-set check per call.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

use crate::bot_turns::OWNER_GATEWAY;
use crate::store::Store;
use crate::{Result, Workbench};

/// A client's change to a session Gateway owns.
pub const GATEWAY_OWNED_REFUSAL: &str =
    "gateway_owned: Only Gateway changes this session: it is a bot's conversation. You can still read it.";

/// A create with `owner: "gateway"` from anything but Gateway's own stream, or of a session that is not Gateway's.
pub const OWNER_REFUSAL: &str = "gateway_owned: Only Gateway's own stream creates a session Gateway owns.";

/// `terminal_run` with `watch: true` in a bot's conversation: its exit would start a turn that no input asked for.
pub const WATCH_REFUSAL: &str = "terminal_invalid_arguments: watch is off in a bot's conversation. Read the command's \
                                 output with terminal_read before the turn ends.";

/// Where a call comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Gateway's own stream.
    Gateway,
    /// An app: through the socket, or relayed by Gateway for a person.
    Client,
}

tokio::task_local! {
    static ORIGIN: Origin;
}

/// The origin of the call this task serves; None for in-host work.
pub fn origin() -> Option<Origin> {
    ORIGIN.try_with(|origin| *origin).ok()
}

/// Runs `call` as a call from `origin`.
pub async fn scoped<F: Future>(origin: Origin, call: F) -> F::Output {
    ORIGIN.scope(origin, call).await
}

/// What a client may still call on a session Gateway owns: reads, and answers to its agent's questions.
const OPEN: &[&str] = &[
    "wb_threads",
    "wb_overview",
    "wb_search",
    "wb_local_history",
    "wb_thread_events",
    "wb_thread_stream",
    "wb_thread_page",
    "wb_synced_thread_page",
    "wb_synced_command_get",
    crate::session_results::snapshot::CALL,
    "wb_message_status",
    "wb_control_recent",
    "wb_changed_turns",
    "wb_changes",
    "wb_turn_files",
    "wb_diff",
    "wb_diff_targets",
    "wb_revert_preview",
    "wb_task_output",
    "wb_connection",
    "wb_pushed_branches",
    "wb_idle_holds",
    "wb_files",
    "wb_file_read",
    "wb_file_preview",
    "wb_file_media",
    "wb_file_search",
    "wb_git_state",
    "wb_mention_prs",
    "wb_approve",
    "wb_app_action_answer",
    "wb_session_start_answer",
    "wb_session_start_dismiss",
];

/// The Gateway-owned sessions, kept in memory for the per-call check, and the first input of each one being created.
#[derive(Default)]
pub(crate) struct Owned {
    threads: Mutex<HashSet<String>>,
    /// The fenced ones among them (`turn_control`): no send reaches them.
    pub(crate) fenced: Mutex<HashSet<String>>,
    /// Their turns' tokens, in memory only (`turn_token`).
    pub(crate) tokens: crate::turn_token::Tokens,
    first_inputs: Mutex<HashMap<String, String>>,
    /// Nexus's notices to a session since its last input, for the next one ([`Workbench::hold_notice`]).
    notices: Mutex<HashMap<String, Vec<String>>>,
    /// Gateway's own stream spoke to this host since it started ([`Workbench::gateway_joined`]).
    joined: AtomicBool,
}

impl Owned {
    pub(crate) fn load(store: &Store) -> Result<Owned> {
        Ok(Owned {
            threads: Mutex::new(store.owned_threads(OWNER_GATEWAY)?.into_iter().collect()),
            fenced: Mutex::new(store.fenced_threads(OWNER_GATEWAY)?.into_iter().collect()),
            ..Owned::default()
        })
    }

    fn threads(&self) -> std::sync::MutexGuard<'_, HashSet<String>> {
        self.threads.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Whether `value` holds, at any depth, a string that is one of `threads`.
fn names_any(value: &Value, threads: &HashSet<String>) -> bool {
    match value {
        Value::String(text) => threads.contains(text),
        Value::Array(items) => items.iter().any(|item| names_any(item, threads)),
        Value::Object(fields) => fields.values().any(|field| names_any(field, threads)),
        _ => false,
    }
}

impl Workbench {
    /// Makes Gateway the owner of session `thread_id`, for good: from its next input on, only Gateway's own stream
    /// changes it, and it keeps receipts and marks (`bot_turns`).
    #[doc(hidden)]
    pub fn set_gateway_owner(&self, thread_id: &str) -> Result<()> {
        self.store().set_thread_owner(thread_id, OWNER_GATEWAY)?;
        if crate::bot_turns::owned(&self.store(), thread_id)? {
            self.inner.gateway.threads().insert(thread_id.to_string());
        }
        Ok(())
    }

    /// Whether Gateway owns session `thread_id`.
    pub fn gateway_owned(&self, thread_id: &str) -> bool {
        self.inner.gateway.threads().contains(thread_id)
    }

    /// Whether a bot's conversation lives on this host: a Gateway-owned session that Gateway has not fenced. It holds
    /// the host against a replacement even between turns ([`Workbench::reserve`]): Gateway checks the host it speaks
    /// to, and another host would end the conversation.
    pub(crate) fn holds_a_conversation(&self) -> bool {
        let threads = self.inner.gateway.threads().clone();
        threads.iter().any(|thread| !self.fenced(thread))
    }

    /// Gateway's own stream joined this host: its hello, or any call from it. Only Gateway opens that stream, and only
    /// to a machine it made for a bot, so from now on only Gateway replaces this host ([`Workbench::reserve_from`]).
    pub fn join_gateway(&self) {
        self.inner.gateway.joined.store(true, Ordering::SeqCst);
    }

    /// Whether Gateway's own stream joined this host since it started ([`Workbench::join_gateway`]).
    pub fn gateway_joined(&self) -> bool {
        self.inner.gateway.joined.load(Ordering::SeqCst)
    }

    /// Whether Gateway fenced its session `thread_id`.
    pub(crate) fn fenced(&self, thread_id: &str) -> bool {
        self.inner
            .gateway
            .fenced
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .contains(thread_id)
    }

    /// The session is gone.
    pub(crate) fn forget_gateway_owner(&self, thread_id: &str) {
        self.inner.gateway.threads().remove(thread_id);
        self.inner
            .gateway
            .fenced
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(thread_id);
        self.forget_turn_tokens(thread_id);
        self.take_first_input(thread_id);
        self.take_held_notices(thread_id);
    }

    /// Refuses call `call` from `origin` when it changes a session Gateway owns (module doc).
    pub fn admit_call(&self, origin: Origin, call: &str, args: &Value) -> Result<()> {
        if origin == Origin::Gateway {
            self.join_gateway();
            return Ok(());
        }
        if OPEN.contains(&call) {
            return Ok(());
        }
        let threads = self.inner.gateway.threads();
        if !threads.is_empty() && names_any(args, &threads) {
            return Err(GATEWAY_OWNED_REFUSAL.into());
        }
        Ok(())
    }

    /// Refuses a send to Gateway-owned session `thread_id` that is not Gateway's: only Gateway's own stream, the
    /// session's creation (`creating`) and the host's own resume or retry (`by_nexus`) start its turns. A fenced
    /// session takes no send at all, its resume included.
    pub(crate) fn admit_send(&self, thread_id: &str, creating: bool, by_nexus: bool) -> Result<()> {
        if self.fenced(thread_id) {
            return Err(crate::turn_control::FENCED_REFUSAL.into());
        }
        if creating || by_nexus || origin() == Some(Origin::Gateway) {
            return Ok(());
        }
        Err(GATEWAY_OWNED_REFUSAL.into())
    }

    /// Refuses a client's stop, interrupt or update of Gateway-owned session `thread_id`. In-host work (a spend
    /// trip, a halt) still reaches it.
    pub(crate) fn admit_control(&self, thread_id: &str) -> Result<()> {
        if origin() == Some(Origin::Client) && self.gateway_owned(thread_id) {
            return Err(GATEWAY_OWNED_REFUSAL.into());
        }
        Ok(())
    }

    /// Readies a session Gateway creates with id `thread_id`: owned before its first row is logged, so that row is
    /// its first input `message_id`'s. Refused from a client, and for a session that exists and is not Gateway's.
    pub(crate) fn prepare_gateway_session(&self, thread_id: &str, message_id: Option<&str>) -> Result<()> {
        if origin() != Some(Origin::Gateway) {
            return Err(OWNER_REFUSAL.into());
        }
        if self.store().thread(thread_id)?.is_some() && !self.gateway_owned(thread_id) {
            return Err(OWNER_REFUSAL.into());
        }
        self.set_gateway_owner(thread_id)?;
        if let Some(id) = message_id.map(str::trim).filter(|id| !id.is_empty()) {
            self.inner
                .gateway
                .first_inputs
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .insert(thread_id.to_string(), id.to_string());
        }
        Ok(())
    }

    /// Keeps Nexus's notice `text` to Gateway-owned session `thread_id` for its next input: a notice neither joins the
    /// running turn nor starts one, and so never interrupts an input's turn. Its row is logged when it comes.
    pub(crate) fn hold_notice(&self, thread_id: &str, text: &str) {
        self.inner
            .gateway
            .notices
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .entry(thread_id.to_string())
            .or_default()
            .push(text.to_string());
    }

    /// The notices held for session `thread_id`'s next input, as one text: back where they were unless that input's
    /// row is logged ([`TakenNotices::logged`]). A repeat of an input that is already in the log, or a send that ends
    /// before its row, takes none of them.
    pub(crate) fn take_notices_for_input<'a>(&'a self, thread_id: &'a str) -> TakenNotices<'a> {
        TakenNotices {
            workbench: self,
            thread_id,
            text: self.take_held_notices(thread_id),
            logged: std::cell::Cell::new(false),
        }
    }

    /// The notices held for session `thread_id`'s next input, once, as one text.
    pub(crate) fn take_held_notices(&self, thread_id: &str) -> Option<String> {
        self.inner
            .gateway
            .notices
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(thread_id)
            .map(|notices| notices.join("\n\n"))
    }
}

/// Notices taken for one input ([`Workbench::take_notices_for_input`]).
pub(crate) struct TakenNotices<'a> {
    workbench: &'a Workbench,
    thread_id: &'a str,
    pub(crate) text: Option<String>,
    logged: std::cell::Cell<bool>,
}

impl TakenNotices<'_> {
    /// The input's row is in the log: the notices went with it.
    pub(crate) fn logged(&self) {
        self.logged.set(true);
    }
}

impl Drop for TakenNotices<'_> {
    fn drop(&mut self) {
        if self.logged.get() {
            return;
        }
        if let Some(text) = self.text.take() {
            self.workbench
                .inner
                .gateway
                .notices
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .entry(self.thread_id.to_string())
                .or_default()
                .insert(0, text);
        }
    }
}

impl Workbench {
    /// The first input's id of Gateway-owned session `thread_id`, once.
    pub(crate) fn take_first_input(&self, thread_id: &str) -> Option<String> {
        self.inner
            .gateway
            .first_inputs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(thread_id)
    }
}
