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

    /// Keeps Nexus's notice `text` to session `thread_id` for its next input. For a Gateway-owned one: a notice neither
    /// joins the running turn nor starts one, and so never interrupts an input's turn. For any other: its agent does not
    /// run now, or the person stopped it before it read the notice. Its row is logged when it comes.
    pub(crate) fn hold_notice(&self, thread_id: &str, text: &str) {
        self.inner
            .gateway
            .notices
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .entry(thread_id.to_string())
            .or_default()
            .push(crate::nexus_note::note(text));
    }

    /// Takes back Nexus's notice `text` that session `thread_id` was not given yet. Whether it was held.
    pub(crate) fn take_back_notice(&self, thread_id: &str, text: &str) -> bool {
        let note = crate::nexus_note::note(text);
        let mut notices = self
            .inner
            .gateway
            .notices
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(held) = notices.get_mut(thread_id) else {
            return false;
        };
        let before = held.len();
        held.retain(|held| *held != note);
        held.len() < before
    }

    /// The notices held for session `thread_id`'s next input: back where they were unless that input's
    /// row is logged ([`TakenNotices::logged`]). A repeat of an input that is already in the log, or a send that ends
    /// before its row, takes none of them. Nor does a slash command, which goes `alone`.
    pub(crate) fn take_notices_for_input<'a>(&'a self, thread_id: &'a str, alone: bool) -> TakenNotices<'a> {
        TakenNotices {
            workbench: self,
            thread_id,
            notices: if alone {
                Vec::new()
            } else {
                self.take_held_notices(thread_id)
            },
            logged: std::cell::Cell::new(false),
        }
    }

    /// The notices held for session `thread_id`'s next input, once.
    pub(crate) fn take_held_notices(&self, thread_id: &str) -> Vec<String> {
        self.inner
            .gateway
            .notices
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(thread_id)
            .unwrap_or_default()
    }
}

/// Notices taken for one input ([`Workbench::take_notices_for_input`]).
pub(crate) struct TakenNotices<'a> {
    workbench: &'a Workbench,
    thread_id: &'a str,
    pub(crate) notices: Vec<String>,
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
        if self.logged.get() || self.notices.is_empty() {
            return;
        }
        self.workbench
            .inner
            .gateway
            .notices
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .entry(self.thread_id.to_string())
            .or_default()
            .splice(0..0, self.notices.drain(..));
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

// Gateway's Stop for one input, and its fence (`turn_control`).

use crate::bot_turns::{self, NOT_OWNED_REFUSAL};
use crate::event::WbEvent;
use crate::store::{Receipt, ReceiptState};
use crate::turn_control::{ENDED, INTERRUPTED, NOT_STARTED};
use crate::{InterruptSource, now_ms};

/// Why an input ended without its own end.
const STOPPED: &str = "interrupted";
const FENCED: &str = "fenced";

/// Where a waiting input is in the live run.
enum Place {
    /// Still in its queue: taken out now.
    TakenOut,
    /// Given to the agent: its turn runs, or begins.
    Running(String),
    /// Not in a live run: the log's queue holds it, or nothing does.
    Absent,
}

impl Workbench {
    /// Stops input `message_id` of Gateway-owned session `thread_id` (module doc): [`INTERRUPTED`] when its turn
    /// ran (or was cut and waits to resume), [`NOT_STARTED`] when it never began, which holds for good, and
    /// [`ENDED`] when its turn had already ended.
    pub fn interrupt_input(&self, thread_id: &str, message_id: &str) -> Result<&'static str> {
        self.admit_control(thread_id)?;
        if !self.gateway_owned(thread_id) {
            return Err(NOT_OWNED_REFUSAL.into());
        }
        // An id the host never logged is cancelled in the transaction that finds it unknown, so a send of it that
        // comes later is refused (`bot_turns::refuse_cancelled`).
        let receipt = self.append_atomic(|store| {
            let receipt = store.receipt(thread_id, message_id)?;
            if receipt.is_none() {
                store.receipt_cancelled(thread_id, message_id, STOPPED, now_ms())?;
            }
            Ok((receipt, Vec::new()))
        })?;
        let Some(receipt) = receipt else {
            return Ok(NOT_STARTED);
        };
        // A waiting input that the agent took meanwhile is stopped as a running one.
        let receipt = match receipt.state {
            ReceiptState::Queued => match self.take_out(thread_id, &receipt, STOPPED)? {
                Some(turn_id) => Receipt {
                    state: ReceiptState::Started,
                    turn_id: Some(turn_id),
                    ..receipt
                },
                None => self.store().receipt(thread_id, message_id)?.unwrap_or(receipt),
            },
            _ => receipt,
        };
        match receipt.state {
            ReceiptState::Cancelled | ReceiptState::Queued => Ok(NOT_STARTED),
            ReceiptState::Ended => Ok(ENDED),
            ReceiptState::Started if receipt.cut => {
                crate::next_login_line::stopped(self, thread_id);
                self.settle_cut(thread_id, STOPPED);
                Ok(INTERRUPTED)
            }
            ReceiptState::Started => {
                let turn = receipt.turn_id.as_deref().unwrap_or_default();
                if self.stop_turn_of(thread_id, InterruptSource::Person, Some(turn))? {
                    self.emit_summary(thread_id);
                    return Ok(INTERRUPTED);
                }
                // Its turn was no longer under way: it ended, or ends now.
                Ok(ENDED)
            }
        }
    }

    /// Fences Gateway-owned session `thread_id` for good (module doc). Fencing it again changes nothing more.
    pub fn fence_thread(&self, thread_id: &str) -> Result<()> {
        self.admit_control(thread_id)?;
        if !self.gateway_owned(thread_id) {
            return Err(NOT_OWNED_REFUSAL.into());
        }
        self.store().fence_thread(thread_id, now_ms())?;
        self.inner
            .gateway
            .fenced
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(thread_id.to_string());
        self.forget_turn_tokens(thread_id);
        let queued = self.store().queued_receipts(thread_id)?;
        for receipt in queued {
            self.take_out(thread_id, &receipt, FENCED)?;
        }
        crate::next_login_line::stopped(self, thread_id);
        self.stop_turn(thread_id, InterruptSource::Person)?;
        self.settle_cut(thread_id, FENCED);
        self.emit_summary(thread_id);
        Ok(())
    }

    /// Takes waiting input `receipt` out of session `thread_id`'s queue and gives it its last end, for `reason`. The
    /// running turn's id instead when the agent already has it; None once it is out.
    fn take_out(&self, thread_id: &str, receipt: &Receipt, reason: &str) -> Result<Option<String>> {
        let seq = receipt.turn_seq.unwrap_or_default();
        let live = self.live(thread_id);
        let place = live.as_ref().map_or(Place::Absent, |live| {
            let mut state = live.state();
            let at = (!state.done)
                .then(|| state.turns.iter().position(|turn| turn.seq == Some(seq)))
                .flatten();
            match at {
                Some(at) if state.turns[at].held.is_some() => {
                    state.turns.remove(at);
                    Place::TakenOut
                }
                Some(at) => Place::Running(state.turns[at].id.clone()),
                None => Place::Absent,
            }
        });
        if let Place::Running(turn_id) = &place {
            return Ok(Some(turn_id.clone()));
        }
        if matches!(place, Place::TakenOut) {
            self.release_message(thread_id, seq);
        }
        // Settled only while still waiting: a turn that took it in the meantime ends it itself.
        self.append_atomic(|store| match store.receipt(thread_id, &receipt.message_id)? {
            Some(waiting) if waiting.state == ReceiptState::Queued => {
                let at = now_ms();
                let cancel = store.append(thread_id, at, &WbEvent::QueueCancel { seq })?;
                let end = bot_turns::settle(store, thread_id, &waiting, reason, at)?;
                Ok(((), vec![cancel, end]))
            }
            _ => Ok(((), Vec::new())),
        })?;
        if let (Place::TakenOut, Some(live)) = (place, live) {
            self.resume_queue(thread_id, &live, false)?;
        }
        Ok(None)
    }
}

// A turn's token, lent to one tool call (`turn_token`).

use std::time::Instant;

use crate::turn_token::{NO_TOKEN, POLL, TOKEN_WAIT, TOOL_WAIT, arguments, lock, matching_call};

impl Workbench {
    /// Keeps `token` for input `message_id` of Gateway-owned session `thread_id`, in place of any it had: Gateway's
    /// own stream only. Tokens of inputs that ended are dropped.
    pub fn set_turn_token(&self, thread_id: &str, message_id: &str, token: &str) -> Result<()> {
        if origin() == Some(Origin::Client) {
            return Err(GATEWAY_OWNED_REFUSAL.into());
        }
        if !self.gateway_owned(thread_id) {
            return Err(crate::bot_turns::NOT_OWNED_REFUSAL.into());
        }
        if self.fenced(thread_id) {
            return Err(crate::turn_control::FENCED_REFUSAL.into());
        }
        let open = |input: &str| self.input_open(thread_id, input);
        let mut tokens = lock(&self.inner.gateway.tokens.tokens);
        let held = tokens.entry(thread_id.to_string()).or_default();
        held.retain(|input, _| open(input));
        held.insert(message_id.to_string(), token.to_string());
        drop(tokens);
        // The calls of an ended input can never match again (`matching_call` reads the turn under way only).
        lock(&self.inner.gateway.tokens.lent).retain(|(thread, input, _)| thread != thread_id || open(input));
        Ok(())
    }

    /// Whether a token is held for input `message_id` of session `thread_id`.
    pub(crate) fn has_turn_token(&self, thread_id: &str, message_id: &str) -> bool {
        lock(&self.inner.gateway.tokens.tokens)
            .get(thread_id)
            .is_some_and(|held| held.contains_key(message_id))
    }

    /// Whether input `input` of session `thread_id` is not over yet: queued, started, or not logged yet.
    fn input_open(&self, thread_id: &str, input: &str) -> bool {
        self.store()
            .receipt(thread_id, input)
            .ok()
            .flatten()
            .is_none_or(|receipt| matches!(receipt.state, ReceiptState::Queued | ReceiptState::Started))
    }

    /// Whether `token` still serves a turn of session `thread_id`: held for an input that has not ended, in a session
    /// Gateway owns that is not fenced. The host asks before each Gateway request it makes with a lent token, so a
    /// call that outlives its turn, a fence or the session sends no more.
    pub fn holds_turn_token(&self, thread_id: &str, token: &str) -> bool {
        if !self.gateway_owned(thread_id) || self.fenced(thread_id) {
            return false;
        }
        let input = lock(&self.inner.gateway.tokens.tokens).get(thread_id).and_then(|held| {
            held.iter()
                .find(|(_, held)| held.as_str() == token)
                .map(|(input, _)| input.clone())
        });
        input.is_some_and(|input| self.input_open(thread_id, &input))
    }

    /// The session is gone, or fenced: its tokens go.
    pub(crate) fn forget_turn_tokens(&self, thread_id: &str) {
        lock(&self.inner.gateway.tokens.tokens).remove(thread_id);
        lock(&self.inner.gateway.tokens.lent).retain(|(thread, ..)| thread != thread_id);
    }

    /// The token for a Gateway call that the host's tool `tool` of MCP server `server` makes for session `thread_id`
    /// with `args` (module doc). None: no token goes. An error when the call is the turn's but Gateway did not give
    /// its token in time.
    pub async fn turn_token_for(
        &self,
        thread_id: &str,
        server: &str,
        tool: &str,
        args: Option<&Value>,
    ) -> Result<Option<String>> {
        if !self.gateway_owned(thread_id) || self.fenced(thread_id) {
            return Ok(None);
        }
        let name = format!("mcp__{server}__{tool}");
        let args = arguments(args);
        let began = Instant::now();
        let input = loop {
            if let Some(input) = self.lend_call(thread_id, &name, &args)? {
                break input;
            }
            if began.elapsed() >= TOOL_WAIT {
                return Ok(None);
            }
            tokio::time::sleep(POLL).await;
        };
        let began = Instant::now();
        loop {
            let token = lock(&self.inner.gateway.tokens.tokens)
                .get(thread_id)
                .and_then(|held| held.get(&input).cloned());
            if token.is_some() {
                return Ok(token);
            }
            if began.elapsed() >= TOKEN_WAIT {
                return Err(NO_TOKEN.into());
            }
            tokio::time::sleep(POLL).await;
        }
    }

    /// Lends the token of the turn under way to call `name` with `args` when it is one of that turn's open tool
    /// calls: the turn's input id, once per `Tool`.
    fn lend_call(&self, thread_id: &str, name: &str, args: &Value) -> Result<Option<String>> {
        let Some(live) = self.live(thread_id) else {
            return Ok(None);
        };
        let Some(turn_id) = live.state().turns.front().map(|turn| turn.id.clone()) else {
            return Ok(None);
        };
        let Some(receipt) = self.store().receipt_of_turn(thread_id, &turn_id)?.filter(|r| !r.cut) else {
            return Ok(None);
        };
        let after = receipt.turn_seq.unwrap_or_default().saturating_sub(1);
        let events = self.reader().events_after(thread_id, after)?;
        let mut lent = lock(&self.inner.gateway.tokens.lent);
        let lent_here: HashSet<String> = lent
            .iter()
            .filter(|(thread, ..)| thread == thread_id)
            .map(|(.., id)| id.clone())
            .collect();
        let Some(tool_id) = matching_call(&events, &turn_id, name, args, &lent_here) else {
            return Ok(None);
        };
        lent.insert((thread_id.to_string(), receipt.message_id.clone(), tool_id));
        Ok(Some(receipt.message_id))
    }
}
