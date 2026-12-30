//! A plan bot's one-time sign-in. A custom bot on its owner's Claude plan runs as one long conversation on a machine
//! Gateway reserves for it. Gateway holds no plan sign-in, so the owner's desktop writes it on that machine
//! once, over SSH only, and tells Gateway. This never starts, claims or sends a run.
//!
//! Each poll ([`Inner::poll_once`]) works for one sign-in only, the one it read first:
//!
//! 1. It reads `GET /v1/bots/plan/sign-ins`: which bots wait for this computer, and whether a run of a bot that still
//!    runs per message waits for the plan (`legacyWaiting`). The read also tells Gateway this computer is here.
//! 2. It syncs the machine list, as before.
//! 3. It claims plan runs only when `legacyWaiting` is true, or when Gateway has no such route (an older Gateway). A
//!    failed read claims nothing this time.
//! 4. It signs in each waiting bot and plan worker ([`Inner::sign_in_bot`]) in the background, one at a time per
//!    conversation and per worker.
//!
//! Every machine the sign-ins name is a bot's, and no sync connects to it. A sync that runs before any read of them
//! for the sign-in now (a focus, a sign-in change) reads them first ([`Inner::name_bot_machines`]).
//!
//! A sign-in reserves the machine (`POST …/conversation/sign-in {accountId}`) unless Gateway already
//! reserved one, then writes `agent.env` for exactly the account Gateway names, over SSH
//! ([`crate::link::write_bot_agent_env`]), replacing any older file. While the machine sets itself up it asks again
//! over SSH, never through Gateway. It checks the file holds that account, reads the list again, and acknowledges
//! (`POST …/conversation/signed-in`) only while the same reservation still waits. An account with no token saved here
//! is never replaced by another: the bot waits.
//!
//! The New bot form holds first sign-ins ([`Cloud::hold_bot_sign_ins`]) until the person's account pick for the bot
//! is saved, so a poll cannot sign a new bot in on another account.
//!
//! A plan worker comes reserved: Gateway names its session, machine and account. Its sign-in writes the same
//! `agent.env` over SSH, checks the list still names that worker unchanged, and acknowledges with
//! `POST …/workers/{session}/signed-in {machineId, accountId}`.

use std::collections::{HashMap, HashSet};
use std::sync::Weak;
use std::sync::atomic::{AtomicBool, Ordering};

use nexus_client::bot_conversation::{self as bc, SignInEntry, SignInKind};
use nexus_desktop_core::daily_active::ensure_install_id;
use sha2::{Digest, Sha256};

use super::plan_accounts::MAIN;
use super::*;
use crate::link::BotEnv;

/// How long a sign-in asks again while the machine sets itself up, as the SSH setup does.
const SETUP_WAIT: Duration = Duration::from_secs(20 * 60);
/// How often it asks.
const ASK_AGAIN: Duration = Duration::from_secs(5);

/// What the sign-ins keep while the app is open.
#[derive(Default)]
pub(super) struct BotSignIns {
    /// The bots whose sign-in runs now.
    running: Mutex<HashSet<String>>,
    /// Holds on first sign-ins: by bot, and `""` for a bot the New bot form is making.
    holds: Mutex<HashMap<String, usize>>,
    /// The machines the sign-ins named, with what they are for (`bot_conversation`, `bot_worker`).
    named: Mutex<HashMap<String, String>>,
    /// The sign-ins were read once for the sign-in now, so [`BotSignIns::named`] holds what they name.
    read: AtomicBool,
}

impl BotSignIns {
    /// Remember the machines `list` names (None: Gateway has no such route, so it names none). Answers the ones named
    /// for the first time.
    fn name_machines(&self, list: Option<&bc::SignIns>) -> Vec<String> {
        let Ok(mut named) = self.named.lock() else {
            return Vec::new();
        };
        self.read.store(true, Ordering::SeqCst);
        let mut new = Vec::new();
        for entry in list.map(|list| list.sign_ins.as_slice()).unwrap_or_default() {
            if let Some(machine) = &entry.machine_id {
                let by = match entry.kind {
                    SignInKind::Worker => "bot_worker",
                    _ => "bot_conversation",
                };
                if named.insert(machine.clone(), by.to_string()).is_none() {
                    new.push(machine.clone());
                }
            }
        }
        new
    }

    /// Forget every named machine: the sign-in changed. The next sync reads the sign-ins again first.
    pub(super) fn forget_named(&self) {
        if let Ok(mut named) = self.named.lock() {
            named.clear();
            self.read.store(false, Ordering::SeqCst);
        }
    }

    /// Whether the sign-ins were read for the sign-in now ([`Inner::name_bot_machines`]).
    pub(super) fn were_read(&self) -> bool {
        self.read.load(Ordering::SeqCst)
    }

    /// Machine `id` was named by a sign-in: a bot's.
    pub(super) fn named(&self, id: &str) -> bool {
        self.named.lock().is_ok_and(|named| named.contains_key(id))
    }

    fn held(&self, bot: &str) -> bool {
        self.holds
            .lock()
            .is_ok_and(|holds| holds.get(bot).is_some_and(|n| *n > 0) || holds.get("").is_some_and(|n| *n > 0))
    }
}

/// Holds the first sign-in of a bot until dropped ([`Cloud::hold_bot_sign_ins`]).
pub struct SignInHold {
    inner: Weak<Inner>,
    bot: String,
}

impl Drop for SignInHold {
    fn drop(&mut self) {
        let Some(inner) = self.inner.upgrade() else { return };
        if let Ok(mut holds) = inner.bot_sign_ins.holds.lock()
            && let Some(n) = holds.get_mut(&self.bot)
        {
            *n = n.saturating_sub(1);
            if *n == 0 {
                holds.remove(&self.bot);
            }
        }
    }
}

/// Releases its bot's place in [`BotSignIns::running`] when the sign-in ends, however it ends.
struct Running<'a> {
    sign_ins: &'a BotSignIns,
    bot: String,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        if let Ok(mut running) = self.sign_ins.running.lock() {
            running.remove(&self.bot);
        }
    }
}

/// The SHA-256 of `text`, lowercase hex, as `sha256sum` prints it.
fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Whether plan runs may be claimed after reading the sign-ins: only while a run of a bot that still runs per message
/// waits (`legacyWaiting`), or when Gateway has no such route. A failed read claims nothing.
fn claims(read: &Result<Option<bc::SignIns>, String>) -> bool {
    match read {
        Ok(Some(list)) => list.legacy_waiting,
        Ok(None) => true,
        Err(error) => {
            eprintln!("nexus-desktop: the bots' sign-ins did not read: {error}");
            false
        }
    }
}

/// Whether `list` still holds `answer`'s reservation for bot `bot`, as the same conversation generation.
fn still_reserved(list: &bc::SignIns, bot: &str, answer: &bc::SignInAnswer) -> bool {
    list.sign_ins.iter().any(|entry| {
        entry.bot_id == bot && entry.kind == SignInKind::Generation && reserved(entry).as_ref() == Some(answer)
    })
}

/// The reservation `entry` names, once Gateway made it.
fn reserved(entry: &SignInEntry) -> Option<bc::SignInAnswer> {
    Some(bc::SignInAnswer {
        generation: entry.generation?,
        machine_id: entry.machine_id.clone()?,
        account_id: entry.account_id.clone()?,
    })
}

impl Cloud {
    /// Holds the first sign-in of bot `bot` (None: of a bot being made) until the hold is dropped: the New bot form
    /// takes one before it sends the bot, and drops it once the person's account pick is saved or the form gives up.
    pub fn hold_bot_sign_ins(&self, bot: Option<&str>) -> SignInHold {
        let bot = bot.unwrap_or_default().to_string();
        if let Ok(mut holds) = self.inner.bot_sign_ins.holds.lock() {
            *holds.entry(bot.clone()).or_default() += 1;
        }
        SignInHold {
            inner: Arc::downgrade(&self.inner),
            bot,
        }
    }
}

impl Inner {
    /// One poll of Gateway for sign-in `owner`: see the module's documentation.
    pub(super) async fn poll_once(self: &Arc<Self>) {
        let Ok(owner) = self.owner() else {
            let _ = self.sync().await;
            return;
        };
        let read = self.read_bot_sign_ins(owner).await;
        self.name_from(owner, &read);
        let _ = self.sync().await;
        if !self.owns(owner) {
            return;
        }
        self.keep_named_machines();
        if claims(&read)
            && let Err(error) = self.claim_bot_runs_as(owner).await
        {
            eprintln!("nexus-desktop: bot runs on the plan: {error}");
        }
        let Ok(Some(list)) = read else { return };
        for entry in list.sign_ins {
            // Marked before the task starts, so the next poll never starts the same sign-in again.
            if !self.begin_sign_in(&entry) {
                continue;
            }
            let weak = self.me.clone();
            self.runtime.spawn_boxed(async move {
                let Some(inner) = weak.upgrade() else { return };
                let _running = Running {
                    sign_ins: &inner.bot_sign_ins,
                    bot: running_key(&entry),
                };
                if let Err(error) = inner.sign_in_bot(owner, entry).await {
                    eprintln!("nexus-desktop: a bot's sign-in: {error}");
                }
            });
        }
    }

    /// Every machine a read of the sign-ins names is a bot's, even one Gateway's machine list does not mark yet: no
    /// sync connects to it. A relay opened to one of them before it was named closes now. A failed read names nothing.
    /// So does the empty answer while cloud machines are unavailable: it does not count as a read. The names are kept
    /// only while `owner` is the sign-in, so an end of it never leaves them behind for the next one.
    fn name_from(&self, owner: Owner, read: &Result<Option<bc::SignIns>, String>) {
        let Ok(list) = read else { return };
        if self.unavailable().is_some() {
            return;
        }
        let new = self
            .while_owner(owner, || self.bot_sign_ins.name_machines(list.as_ref()))
            .unwrap_or_default();
        for machine in new {
            self.let_go(&machine);
        }
    }

    /// Reads the sign-ins for `owner` once, before the first machine list of a sign-in: a sync from a focus, a sign-in
    /// change or the account then never connects to a bot's machine before the 30 s poll names it.
    pub(super) async fn name_bot_machines(&self, owner: Owner) {
        // Without cloud machines there is nothing to name yet: the first sync once they are available reads them.
        if self.bot_sign_ins.were_read() || self.unavailable().is_some() {
            return;
        }
        let read = self.read_bot_sign_ins(owner).await;
        self.name_from(owner, &read);
    }

    /// Whether sign-in `owner` may claim plan runs now ([`claims`]), from a fresh read of the sign-ins.
    pub(super) async fn may_claim(&self, owner: Owner) -> bool {
        claims(&self.read_bot_sign_ins(owner).await)
    }

    /// Whether Gateway still lists `signing`'s reservation for this computer.
    async fn reservation_holds(&self, gateway: &Owned, signing: &Signing) -> Result<bool, String> {
        let list = gateway
            .gateway()
            .map_err(|e| e.to_string())?
            .plan_sign_ins(&self.computer_id()?, true)
            .await
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
        Ok(signing.holds(&list))
    }

    /// Saves the mark on each saved machine a sign-in named, so a start after a restart leaves it alone too.
    fn keep_named_machines(&self) {
        let Ok(named) = self.bot_sign_ins.named.lock().map(|named| named.clone()) else {
            return;
        };
        if named.is_empty() {
            return;
        }
        let _ = self.env.update_settings(&mut |settings| {
            for machine in settings.machines.iter_mut() {
                let Some(by) = named.get(&machine.id) else { continue };
                if let Some(cloud) = machine.cloud.as_mut()
                    && cloud.managed_by.is_none()
                {
                    cloud.managed_by = Some(by.clone());
                }
            }
        });
    }

    /// Marks `entry` as signing in, unless it already is or a bot's first sign-in is held: whether it may start.
    fn begin_sign_in(&self, entry: &SignInEntry) -> bool {
        // A first sign-in waits while the person's account pick for the bot is not saved yet. A worker's machine and
        // account are Gateway's reservation already.
        if entry.kind == SignInKind::Generation && reserved(entry).is_none() && self.bot_sign_ins.held(&entry.bot_id) {
            return false;
        }
        // A worker entry that names no session cannot sign in, and must not take its conversation's place meanwhile.
        if entry.kind == SignInKind::Worker && entry.worker_session_id.is_none() {
            return false;
        }
        self.bot_sign_ins
            .running
            .lock()
            .is_ok_and(|mut running| running.insert(running_key(entry)))
    }

    /// `GET /v1/bots/plan/sign-ins` for sign-in `owner`. None: this Gateway has no such route.
    async fn read_bot_sign_ins(&self, owner: Owner) -> Result<Option<bc::SignIns>, String> {
        if self.unavailable().is_some() {
            return Ok(Some(bc::SignIns::default()));
        }
        let computer = self.computer_id()?;
        let claude = self.bot_account(owner, "").is_some();
        let gateway = self.provider(owner)?;
        gateway
            .gateway()
            .map_err(|e| e.to_string())?
            .plan_sign_ins(&computer, claude)
            .await
            .map_err(|e| e.to_string())
    }

    fn computer_id(&self) -> Result<String, String> {
        ensure_install_id(&self.env.data_dir()).ok_or_else(|| "Could not save this computer's id.".to_string())
    }

    /// The account bot `bot` signs in with: its pinned login's, else the one new sessions start on. The token every
    /// machine gets is account [`MAIN`].
    fn sign_in_account(&self, owner: Owner, bot: &str) -> Result<String, String> {
        let account = self
            .bot_account(owner, bot)
            .ok_or_else(|| "No Claude account is saved for cloud sessions on this computer.".to_string())?;
        Ok(if account.is_empty() { MAIN.to_string() } else { account })
    }

    /// Signs `entry` in for sign-in `owner`, a bot's conversation or one of its plan workers, once
    /// [`Inner::begin_sign_in`] let it start: see the module's documentation.
    async fn sign_in_bot(self: &Arc<Self>, owner: Owner, entry: SignInEntry) -> Result<(), String> {
        let bot = entry.bot_id.clone();
        let gateway = self.provider(owner)?;
        let signing = match (entry.kind, reserved(&entry)) {
            (SignInKind::Worker, _) => {
                Signing::worker(&entry).ok_or("A plan worker's entry names no session, machine or account.")?
            }
            (_, Some(answer)) => Signing::Conversation { bot, answer },
            (_, None) => {
                let body = bc::SignInRequest {
                    account_id: self.sign_in_account(owner, &bot)?,
                };
                let answer = gateway
                    .gateway()
                    .map_err(|e| e.to_string())?
                    .bot_sign_in(&bot, &body)
                    .await
                    .map_err(|e| e.to_string())?;
                Signing::Conversation { bot, answer }
            }
        };
        let machine = signing.machine().to_string();
        // Gateway's machine read now, apart from the sign-in list, must mark it for this kind of bot machine. It comes
        // first, so a machine it does not mark is neither named here nor let go.
        let found = gateway.machine(&machine).await.map_err(|e| e.to_string())?;
        if found.id != machine || found.managed_by.as_deref() != Some(signing.by()) {
            return Err(format!(
                "Machine {machine} is not marked as the bot's: nothing is written there."
            ));
        }
        // Named only while `owner` is the sign-in, as a read's names are: an end of it never leaves this one behind.
        let new = self
            .while_owner(owner, || {
                self.bot_sign_ins
                    .named
                    .lock()
                    .is_ok_and(|mut named| named.insert(machine.clone(), signing.by().into()).is_none())
            })
            .ok_or_else(|| CHANGED.to_string())?;
        // A relay a sync opened before this reservation named the machine closes, as for a read's names.
        if new {
            self.let_go(&machine);
        }
        // Saved here as a bot's machine, so nothing connects to it in the ordinary way.
        if self.setting(&machine).is_none() {
            self.sync().await?;
        }
        let account = signing.account().to_string();
        let token = self
            .while_owner(owner, || self.saved_token(owner, &account))
            .flatten()
            .ok_or_else(|| format!("Account {account} has no token on this computer: the bot waits."))?;
        let agent_env = agent_env(Some(token)).ok_or_else(|| "The account's token is empty.".to_string())?;
        let target = self.ssh_target(owner, &machine, &self.live_of(&machine)).await?;
        let started = Instant::now();
        let written = loop {
            self.still(owner)?;
            match self
                .env
                .write_bot_env(&target, &agent_env)
                .await
                .map_err(|e| e.to_string())?
            {
                BotEnv::Written { sha256 } => break sha256,
                BotEnv::Wait if started.elapsed() < SETUP_WAIT => {
                    tokio::time::sleep(ASK_AGAIN).await;
                    // A reservation Gateway let go of meanwhile frees the bot for its next one.
                    if !self.reservation_holds(&gateway, &signing).await? {
                        return Ok(());
                    }
                }
                BotEnv::Wait => {
                    return Err("The bot's machine is still setting itself up: the next poll tries again.".into());
                }
            }
        };
        if written != sha256_hex(&agent_env) {
            return Err("The bot's machine did not keep its sign-in.".into());
        }
        // Acknowledged only while the same reservation still waits for this computer.
        if !self.reservation_holds(&gateway, &signing).await? {
            return Ok(());
        }
        self.still(owner)?;
        let gateway = gateway.gateway().map_err(|e| e.to_string())?;
        let acked = match signing {
            Signing::Conversation { bot, answer } => {
                let ack = bc::SignedIn {
                    generation: answer.generation,
                    machine_id: answer.machine_id,
                    account_id: answer.account_id,
                };
                gateway.bot_signed_in(&bot, &ack).await
            }
            Signing::Worker {
                bot,
                session,
                machine,
                account,
            } => {
                let ack = bc::WorkerSignedIn {
                    machine_id: machine,
                    account_id: account,
                };
                gateway.worker_signed_in(&bot, &session, &ack).await
            }
        };
        acked.map_err(|e| e.to_string())
    }
}

/// What one sign-in is for: a bot's conversation, or one of its plan workers.
#[derive(Debug, Clone, PartialEq)]
enum Signing {
    /// The conversation's reservation: its generation, machine and account.
    Conversation { bot: String, answer: bc::SignInAnswer },
    /// A plan worker Gateway reserved: its session, machine and account.
    Worker {
        bot: String,
        session: String,
        machine: String,
        account: String,
    },
}

impl Signing {
    /// Plan worker `entry`, once its entry names everything a sign-in needs.
    fn worker(entry: &SignInEntry) -> Option<Signing> {
        Some(Signing::Worker {
            bot: entry.bot_id.clone(),
            session: entry.worker_session_id.clone().filter(|s| !s.is_empty())?,
            machine: entry.machine_id.clone().filter(|m| !m.is_empty())?,
            account: entry.account_id.clone().filter(|a| !a.is_empty())?,
        })
    }

    fn machine(&self) -> &str {
        match self {
            Signing::Conversation { answer, .. } => &answer.machine_id,
            Signing::Worker { machine, .. } => machine,
        }
    }

    fn account(&self) -> &str {
        match self {
            Signing::Conversation { answer, .. } => &answer.account_id,
            Signing::Worker { account, .. } => account,
        }
    }

    /// The machine's `managedBy`.
    fn by(&self) -> &'static str {
        match self {
            Signing::Conversation { .. } => "bot_conversation",
            Signing::Worker { .. } => "bot_worker",
        }
    }

    /// Whether `list` still holds this reservation, unchanged.
    fn holds(&self, list: &bc::SignIns) -> bool {
        match self {
            Signing::Conversation { bot, answer } => still_reserved(list, bot, answer),
            Signing::Worker { .. } => list
                .sign_ins
                .iter()
                .filter(|entry| entry.kind == SignInKind::Worker)
                .any(|entry| Signing::worker(entry).as_ref() == Some(self)),
        }
    }
}

/// The key of `entry`'s sign-in in [`BotSignIns::running`]: its bot for a conversation, its session for a worker, so
/// a bot's workers sign in alongside its conversation.
fn running_key(entry: &SignInEntry) -> String {
    match (entry.kind, &entry.worker_session_id) {
        (SignInKind::Worker, Some(session)) => format!("{}/{session}", entry.bot_id),
        _ => entry.bot_id.clone(),
    }
}

#[cfg(test)]
#[path = "bot_sign_in_tests.rs"]
mod tests;
