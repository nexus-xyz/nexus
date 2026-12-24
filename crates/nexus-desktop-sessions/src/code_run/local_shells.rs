//! The commands that a session's agent shares with the person, over the core protocol: for the sessions on this computer,
//! and on a server over SSH (`machines/core_servers.rs`).
//!
//! The Commands pane makes the calls of the workbench's shared terminal ([`nexus_workbench::Workbench::terminal`]).
//! Here they become the protocol's. The engine is this app's own workbench or the background service
//! (`CodeRunner::core`), or the server's host.
//!
//! The older call answers for an engine that is away or too old, and for a list or output that the protocol refused. A
//! change that got no answer never goes the older way too: it would happen twice.

use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use futures::{FutureExt as _, StreamExt as _};
use nexus_protocol::hello::Feature;
use nexus_protocol::ops::{
    ChangeTerminal, CloseTerminal, ListAgentInputs, ListTerminals, OpenTerminal, Operation, ResizeTerminal,
    WriteTerminal,
};
use nexus_protocol::terminals::{
    ChangeTerminalArgs, CloseTerminalArgs, ListAgentInputsArgs, ListTerminalsAnswer, ListTerminalsArgs,
    OpenTerminalArgs, ResizeTerminalArgs, Terminal, TerminalChange, TerminalDriver, TerminalKind, TerminalPush,
    TerminalState, WriteTerminalArgs,
};
use nexus_protocol::wire::Bytes;
use nexus_protocol_client::{CallError, Client, Watch, WatchItem};
use nexus_task::SpawnBoxed as _;
use serde_json::{Value, json};
use tokio::time::Instant;

/// How many times a change goes out when the engine does not answer. Each has the same key, so it counts once.
const TRIES: usize = 3;
/// How long the first read of a command waits for the output it already has.
const FIRST: Duration = Duration::from_secs(1);
/// Output that nobody read for this long is no longer followed.
const IDLE: Duration = Duration::from_secs(10);
/// A list this new answers again. The pane asks each 50 ms while a command runs, and the engine counts the calls.
const FRESH: Duration = Duration::from_millis(100);
/// How long the commands of the older pages stay as they were read. They ended, so only a change by the person moves
/// them: one from this app shows at once, one from another app after this.
const OLDER: Duration = Duration::from_secs(10);
/// The size of a new shell until the pane says its own.
const SIZE: (u16, u16) = (100, 30);
/// The most one read gives, when the pane does not say.
const READ: u64 = 64 * 1024;

/// The output of one command from a cursor on. Two windows that show a command each have their own.
struct Follower {
    session: String,
    terminal: String,
    /// The cursor after the last byte that was read.
    at: u64,
    /// None once the command ended: nothing comes after `at`.
    watch: Option<Watch<TerminalPush>>,
    read: Instant,
}

/// The last list of one session.
struct Listed {
    session: String,
    asked: Instant,
    commands: Vec<Value>,
    /// The commands of the first page that were open. One that ended since can be on an older page now.
    open: Vec<String>,
    /// Where the older pages start.
    next: Option<String>,
    older: Vec<Value>,
    older_asked: Instant,
}

impl Listed {
    /// The older pages, when they are still as they were read, for a new first page.
    fn older(self, first: &ListTerminalsAnswer) -> Option<(Vec<Value>, Instant)> {
        let listed = |id: &String| first.terminals.iter().any(|terminal| terminal.id == *id);
        let same = self.next == first.next && self.older_asked.elapsed() < OLDER && self.open.iter().all(listed);
        same.then_some((self.older, self.older_asked))
    }
}

/// The commands whose output this app follows, and the lists it read.
#[derive(Default)]
pub(crate) struct LocalShells(Mutex<Followed>);

#[derive(Default)]
struct Followed {
    followers: Vec<Follower>,
    lists: Vec<Listed>,
    /// When this app last changed a command. A list that was asked before it can be old.
    changed: Option<Instant>,
    /// [`forget_idle`] runs.
    looks: bool,
}

/// The feature an engine needs to do `op` over the protocol. None: the protocol has no word for it.
fn needs(op: &str, args: &Value) -> Option<Feature> {
    match op {
        "list" | "submissions" => Some(Feature::CommandHistory),
        "read" | "input" | "resize" | "delete" | "stage_shell" | "request_user" => Some(Feature::SharedCommands),
        op => change(op, args).map(|_| Feature::SharedCommands),
    }
}

fn text(args: &Value, name: &str) -> Option<String> {
    args[name].as_str().map(str::to_owned)
}

/// The protocol's word for the older `op`. None: it has none.
fn change(op: &str, args: &Value) -> Option<TerminalChange> {
    Some(match op {
        "execute" => TerminalChange::Run {
            command: text(args, "command"),
            expected: text(args, "expected_command"),
            private: args["private"].as_bool() == Some(true),
        },
        "decline" => TerminalChange::Decline,
        "stop" => TerminalChange::Stop,
        "take" => TerminalChange::Take,
        "return" => TerminalChange::Return,
        "private" => TerminalChange::Hide,
        "unhide" => TerminalChange::Share { result: None },
        "share" => TerminalChange::Share {
            result: Some(text(args, "result")?),
        },
        "move" => TerminalChange::Background {
            on: !args["waits"].as_bool()?,
        },
        "rename" => TerminalChange::Rename {
            title: text(args, "name")?,
        },
        "restore" => TerminalChange::Restore,
        _ => return None,
    })
}

/// The command as the pane reads it from the older calls.
fn info(terminal: &Terminal) -> Value {
    let record = terminal.record;
    // The agent's own tools ran it, and Nexus only knows of it.
    let bypass = terminal.bypass.as_ref();
    let status = match &terminal.state {
        TerminalState::Lost => "unknown",
        // The agent's own tools run it.
        TerminalState::Running if record => "providerPending",
        state => state.as_str(),
    };
    json!({
        "id": terminal.id,
        "name": terminal.title,
        "interactive": terminal.command.is_none(),
        "command": terminal.command.as_deref().unwrap_or("Interactive shell"),
        "reason": terminal.reason.as_ref().or(bypass),
        "cwd": terminal.folder.as_deref().unwrap_or_default(),
        "status": status,
        "createdAt": millis(&terminal.created_at.0),
        "private": terminal.private,
        "owner": match terminal.driver {
            TerminalDriver::Person => "user",
            _ if bypass.is_some() => "provider",
            _ => "agent",
        },
        "route": if bypass.is_some() { "externalObserved" } else { "workbench" },
        "exitCode": terminal.exit_code.map(i32::cast_unsigned),
        "restored": record && bypass.is_none(),
        "inputCount": terminal.agent_inputs,
        "stopRequested": terminal.stopping,
        "waits": !terminal.background,
        "bypassReason": bypass,
        "bypassCode": terminal.bypass_code,
    })
}

fn millis(time: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(time).map_or(0, |time| time.timestamp_millis())
}

/// Makes one change, and says it again when no answer came.
async fn once<O: Operation>(client: &Client, args: &O::Args) -> Result<O::Answer, CallError> {
    let mut last = CallError::Lost;
    for _ in 0..TRIES {
        match client.call::<O>(args).await {
            Err(lost @ (CallError::Lost | CallError::TimedOut)) => last = lost,
            done => return done,
        }
    }
    Err(last)
}

fn said(error: CallError) -> String {
    match error {
        CallError::Refused(error) => error.message,
        CallError::Lost | CallError::TimedOut => {
            "Nexus did not say whether it did this. Check the command before you try again.".to_owned()
        }
        error => error.to_string(),
    }
}

/// One change to a session's commands.
struct Change {
    client: Client,
    session: String,
}

impl Change {
    async fn to(&self, terminal: String, change: TerminalChange) -> Result<Value, CallError> {
        let args = ChangeTerminalArgs {
            session: self.session.clone(),
            terminal,
            change,
            idempotency_key: Client::new_key(),
        };
        let changed = once::<ChangeTerminal>(&self.client, &args).await?;
        Ok(info(&changed.terminal))
    }

    /// Runs the person's own command, or opens a shell, where the agent can read it. It runs at once.
    async fn open(&self, command: Option<String>, name: Option<String>) -> Result<Value, CallError> {
        let args = OpenTerminalArgs {
            session: self.session.clone(),
            cols: SIZE.0,
            rows: SIZE.1,
            command,
            shared: true,
            idempotency_key: Client::new_key(),
        };
        let opened = once::<OpenTerminal>(&self.client, &args).await?.terminal;
        let Some(title) = name else {
            return Ok(info(&opened));
        };
        // It runs now, so a name that does not take is no reason to say that it failed.
        let named = self.to(opened.id.clone(), TerminalChange::Rename { title }).await;
        Ok(named.unwrap_or_else(|_| info(&opened)))
    }

    async fn make(self, op: &str, args: &Value) -> Result<Value, String> {
        let done = match op {
            "stage_shell" => self.open(None, None).await,
            "request_user" if args["review_of"].is_null() => {
                let command = text(args, "command").ok_or("The command has no text.")?;
                self.open(Some(command), text(args, "name")).await
            }
            "request_user" => {
                let declined = text(args, "review_of").ok_or("There is no command to review.")?;
                let command = text(args, "command");
                self.to(declined, TerminalChange::AskAgain { command }).await
            }
            op => {
                let terminal = text(args, "id").ok_or("There is no command to change.")?;
                match op {
                    "input" => return self.types(terminal, args).await,
                    "resize" => self.resize(terminal, args).await,
                    "delete" => self.close(terminal).await,
                    op => {
                        let change = change(op, args).ok_or("Nexus does not know this change.")?;
                        self.to(terminal, change).await
                    }
                }
            }
        };
        done.map_err(said)
    }

    /// The pane sends one write at a time, each below the engine's limit.
    async fn types(&self, terminal: String, args: &Value) -> Result<Value, String> {
        let write = WriteTerminalArgs {
            session: self.session.clone(),
            terminal,
            data: STANDARD.encode(args["data"].as_str().unwrap_or_default()),
            idempotency_key: Client::new_key(),
        };
        match once::<WriteTerminal>(&self.client, &write).await {
            Ok(_) => Ok(Value::Null),
            // The program reads no keys now, and the engine took none of these: the pane sends them again.
            Err(CallError::Refused(error)) if error.code == "server_error" => {
                Err(format!("terminal_input_busy: {}", error.message))
            }
            Err(error) => Err(said(error)),
        }
    }

    async fn resize(&self, terminal: String, args: &Value) -> Result<Value, CallError> {
        let side = |name: &str, or: u16| args[name].as_u64().and_then(|n| u16::try_from(n).ok()).unwrap_or(or);
        let resize = ResizeTerminalArgs {
            session: self.session.clone(),
            terminal,
            cols: side("cols", SIZE.0),
            rows: side("rows", SIZE.1),
            idempotency_key: Client::new_key(),
        };
        match once::<ResizeTerminal>(&self.client, &resize).await {
            // It ended, so it has no size. The person asked for nothing: the pane sends its own size.
            Err(CallError::Refused(error)) if error.code == "terminal_wrong_state" => Ok(Value::Null),
            done => done.map(|_| Value::Null),
        }
    }

    /// Takes a command that ended off the list.
    async fn close(&self, terminal: String) -> Result<Value, CallError> {
        let close = CloseTerminalArgs {
            session: self.session.clone(),
            terminal,
            idempotency_key: Client::new_key(),
        };
        once::<CloseTerminal>(&self.client, &close).await.map(|_| Value::Null)
    }
}

/// What a read gives the pane.
#[derive(Default)]
struct Read {
    bytes: Vec<u8>,
    truncated: bool,
}

impl Follower {
    fn new(client: &Client, session: &str, terminal: &str, at: u64) -> Follower {
        Follower {
            session: session.to_owned(),
            terminal: terminal.to_owned(),
            at,
            watch: Some(client.watch_terminal(session, terminal, Bytes(at))),
            read: Instant::now(),
        }
    }

    /// What came since the last read, about `most` bytes. `new`: it waits for the output the command already has, so
    /// a row that opens shows it at once. None: the protocol does not have it.
    async fn read(&mut self, new: bool, most: usize) -> Option<Read> {
        self.read = Instant::now();
        let until = self.read + FIRST;
        let mut read = Read::default();
        // How far the engine said that the output goes. None: it has not said it yet.
        let mut head = (!new).then_some(self.at);
        while read.bytes.len() < most {
            let Some(watch) = &mut self.watch else { break };
            let next = if head.is_some_and(|head| self.at >= head) {
                watch.next().now_or_never()
            } else {
                tokio::time::timeout_at(until, watch.next()).await.ok()
            };
            // Nothing more for now.
            let Some(next) = next else { break };
            match next? {
                WatchItem::Started { head: now, .. } => head = head.or(Some(now.0)),
                WatchItem::Push(TerminalPush::Output(output)) => {
                    if output.truncated {
                        read = Read {
                            bytes: Vec::new(),
                            truncated: true,
                        };
                    }
                    self.at = output.end().0;
                    read.bytes.extend(STANDARD.decode(output.data).ok()?);
                }
                WatchItem::Push(TerminalPush::Exit(_)) => self.watch = None,
                WatchItem::Push(TerminalPush::Lagged(_) | TerminalPush::Ended(_)) => {}
                WatchItem::Restarted(_) => {
                    self.at = 0;
                    read = Read {
                        bytes: Vec::new(),
                        truncated: true,
                    };
                }
                WatchItem::Ended(_) => return None,
            }
        }
        Some(read)
    }
}

impl LocalShells {
    fn with<T>(&self, change: impl FnOnce(&mut Followed) -> T) -> T {
        change(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// `op` on a command of `session`, as [`nexus_workbench::Workbench::terminal`] answers it. None: the older call
    /// has to answer.
    pub(crate) async fn call(
        self: &Arc<Self>,
        client: Option<Client>,
        session: &str,
        op: &str,
        args: &Value,
    ) -> Option<Result<Value, String>> {
        let client = client.filter(|client| {
            let has = |feature| client.hello().is_some_and(|hello| hello.features.contains(&feature));
            needs(op, args).is_some_and(has)
        })?;
        match op {
            "read" => return self.read(&client, session, args).await.map(Ok),
            "list" => return self.list(&client, session).await.ok().map(|list| Ok(list.into())),
            "submissions" => return agent_inputs(&client, session, args).await.map(Ok),
            _ => {}
        }
        let change = Change {
            client,
            session: session.to_owned(),
        };
        let done = change.make(op, args).await;
        self.with(|followed| {
            followed.changed = Some(Instant::now());
            followed.lists.retain(|list| list.session != session);
        });
        Some(done)
    }

    /// The session's shared commands, all pages of them.
    async fn list(self: &Arc<Self>, client: &Client, session: &str) -> Result<Vec<Value>, CallError> {
        let asked = Instant::now();
        let is = |list: &Listed| list.session == session;
        let fresh = |list: &&Listed| is(list) && list.asked.elapsed() < FRESH;
        if let Some(commands) = self.with(|followed| Some(followed.lists.iter().find(fresh)?.commands.clone())) {
            return Ok(commands);
        }
        let page = async |cursor| {
            let args = ListTerminalsArgs {
                session: session.to_owned(),
                cursor,
                limit: None,
            };
            client.call::<ListTerminals>(&args).await
        };
        let first = page(None).await?;
        let known = self.with(|followed| {
            let at = followed.lists.iter().position(is)?;
            Some(followed.lists.swap_remove(at))
        });
        let (older, older_asked) = match known.and_then(|known| known.older(&first)) {
            Some(older) => older,
            None => {
                let (mut older, mut next) = (Vec::new(), first.next.clone());
                while let Some(cursor) = next {
                    let page = page(Some(cursor)).await?;
                    older.splice(0..0, page.terminals.iter().map(info));
                    next = page.next;
                }
                (older, asked)
            }
        };
        let mine = || first.terminals.iter().filter(|one| one.kind == TerminalKind::Command);
        // A command that ended while the pages came is on two of them.
        let once = |one: &&Value| mine().all(|new| one["id"] != new.id.as_str());
        let commands: Vec<Value> = older.iter().filter(once).cloned().chain(mine().map(info)).collect();
        let open = mine().filter(|one| one.ended_at.is_none()).map(|one| one.id.clone());
        let list = Listed {
            session: session.to_owned(),
            asked,
            commands: commands.clone(),
            open: open.collect(),
            next: first.next.clone(),
            older,
            older_asked,
        };
        self.keeps(|followed| {
            if followed.changed.is_none_or(|changed| changed < asked) {
                followed.lists.retain(|list| !is(list));
                followed.lists.push(list);
            }
        });
        Ok(commands)
    }

    /// Keeps something that [`forget_idle`] later drops.
    fn keeps(self: &Arc<Self>, keep: impl FnOnce(&mut Followed)) {
        let looks = self.with(|followed| {
            keep(followed);
            std::mem::replace(&mut followed.looks, true)
        });
        if !looks {
            tokio::runtime::Handle::current().spawn_boxed(forget_idle(Arc::downgrade(self)));
        }
    }

    async fn read(self: &Arc<Self>, client: &Client, session: &str, args: &Value) -> Option<Value> {
        let terminal = args["id"].as_str()?;
        let after = args["after"].as_u64().unwrap_or(0);
        let most = args["max_bytes"].as_u64().unwrap_or(READ);
        let known = self.with(|followed| {
            let is = |one: &Follower| one.at == after && one.terminal == terminal && one.session == session;
            let at = followed.followers.iter().position(is)?;
            Some(followed.followers.swap_remove(at))
        });
        let new = known.is_none();
        let mut follower = known.unwrap_or_else(|| Follower::new(client, session, terminal, after));
        let read = follower.read(new, usize::try_from(most).unwrap_or(usize::MAX)).await?;
        let next = follower.at;
        self.keeps(|followed| followed.followers.push(follower));
        Some(json!({ "bytes": read.bytes, "next": next, "truncated": read.truncated }))
    }
}

/// What the agent typed in a shell. None: the older call has to answer.
async fn agent_inputs(client: &Client, session: &str, args: &Value) -> Option<Value> {
    let args = ListAgentInputsArgs {
        session: session.to_owned(),
        terminal: text(args, "id")?,
    };
    let typed = client.call::<ListAgentInputs>(&args).await.ok()?;
    let inputs: Vec<String> = typed.inputs.into_iter().map(|input| input.text).collect();
    Some(json!({ "inputs": inputs, "truncated": typed.truncated }))
}

/// Ends the watches that nobody reads, such as after the pane closed. It goes once there are none.
async fn forget_idle(shells: Weak<LocalShells>) {
    loop {
        tokio::time::sleep(IDLE).await;
        let Some(shells) = shells.upgrade() else { return };
        let looks = shells.with(|followed| {
            followed.followers.retain(|one| one.read.elapsed() < IDLE);
            followed.lists.retain(|one| one.asked.elapsed() < IDLE);
            followed.looks = !(followed.followers.is_empty() && followed.lists.is_empty());
            followed.looks
        });
        if !looks {
            return;
        }
    }
}

#[cfg(test)]
#[path = "local_shells_tests.rs"]
pub(crate) mod tests;
