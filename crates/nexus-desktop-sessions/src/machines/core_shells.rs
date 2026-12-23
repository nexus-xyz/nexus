//! A cloud session's shells, over the core protocol.
//!
//! The Terminal tab makes the calls that a machine's host takes (`wb_shell_*`, `nexus_workbench::shell_pty`). For a
//! session whose log comes over the protocol (`core_log.rs`), a shell opens at Gateway, and its calls become the
//! protocol's. The output goes on from the app's cursor after a drop, with no byte lost and none twice.
//!
//! A shell that Gateway does not open opens on the machine over the relay, as before. So does a project's command,
//! which the protocol has no call for.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use futures::channel::oneshot;
use futures::future::BoxFuture;
use futures::{FutureExt as _, StreamExt as _};
use nexus_protocol::hello::Feature;
use nexus_protocol::ops::{CloseTerminal, OpenTerminal, ResizeTerminal, WriteTerminal};
use nexus_protocol::terminals::{
    CloseTerminalArgs, OpenTerminalArgs, ResizeTerminalArgs, TerminalPush, WriteTerminalArgs,
};
use nexus_protocol::wire::Bytes;
use nexus_protocol_client::{CallError, Client, Status, Watch, WatchItem};
use nexus_task::SpawnBoxed as _;
use nexus_workbench::shell_pty::{self, ReadOut};
use serde_json::{Value, json};
use tokio::time::Instant;

use super::Machines;

/// How often a read that waits for output looks at the connection.
const LOOK: Duration = Duration::from_secs(1);
/// The most typing one call carries, when the server does not say.
const WRITE: usize = 4 * 1024;
const NO_CONNECTION: &str = "No connection to Nexus.";

/// A shell that opened at Gateway.
struct Shell {
    client: Client,
    session: String,
    terminal: String,
    /// Its output. None before the first read, and after the server ended it.
    output: tokio::sync::Mutex<Option<Watch<TerminalPush>>>,
}

/// The shells that opened at Gateway, by machine and id. Any other id is the machine's own.
#[derive(Default)]
pub(super) struct CoreShells(Mutex<HashMap<(String, String), Arc<Shell>>>);

impl CoreShells {
    fn with<T>(&self, change: impl FnOnce(&mut HashMap<(String, String), Arc<Shell>>) -> T) -> Option<T> {
        self.0.lock().ok().map(|mut shells| change(&mut shells))
    }
}

/// None: Gateway did not open the shell, so the machine can.
type Work = BoxFuture<'static, Option<Result<Value, String>>>;

impl Machines {
    /// The shell call `call` (`nexus_workbench::shell_pty::CALLS`) on `machine`: over the protocol for a session that
    /// comes that way, else over the relay.
    pub fn shell(&self, machine: &str, call: &str, args: Value) -> oneshot::Receiver<Result<Value, String>> {
        let Some(work) = self.shell_over_core(machine, call, &args) else {
            return self.call(machine, call, args);
        };
        let (answer, answered) = oneshot::channel();
        let (me, machine, call) = (self.me.clone(), machine.to_owned(), call.to_owned());
        self.runtime.spawn_boxed(async move {
            let done = match work.await {
                Some(done) => done,
                None => {
                    let Some(relayed) = me.upgrade().map(|machines| machines.call(&machine, &call, args)) else {
                        return;
                    };
                    relayed.await.unwrap_or_else(|_| Err(super::ANSWER_LOST.to_owned()))
                }
            };
            let _ = answer.send(done);
        });
        answered
    }

    fn shell_over_core(&self, machine: &str, call: &str, args: &Value) -> Option<Work> {
        if call == shell_pty::OPEN {
            return self.open_shell(machine, args);
        }
        let key = (machine.to_owned(), args["id"].as_str()?.to_owned());
        let find = |shells: &mut HashMap<_, Arc<Shell>>| match call {
            shell_pty::CLOSE => shells.remove(&key),
            _ => shells.get(&key).cloned(),
        };
        let shell = self.core_shells.with(find)??;
        let number = |name: &str| args[name].as_u64();
        Some(match call {
            shell_pty::READ => {
                let (after, wait) = (number("after")?, Duration::from_millis(number("waitMs")?));
                async move { Some(shell.read(after, wait).await) }.boxed()
            }
            shell_pty::INPUT => {
                let bytes = STANDARD.decode(args["data"].as_str()?).ok()?;
                async move { Some(shell.write(&bytes).await) }.boxed()
            }
            shell_pty::RESIZE => {
                let (cols, rows) = size(args)?;
                async move { Some(shell.resize(cols, rows).await) }.boxed()
            }
            _ => async move { Some(shell.close().await) }.boxed(),
        })
    }

    fn open_shell(&self, machine: &str, args: &Value) -> Option<Work> {
        if !args["command"].is_null() {
            return None;
        }
        let (client, session) = self.over_core(machine, args["threadId"].as_str()?)?;
        if !client.hello()?.features.contains(&Feature::Terminals) {
            return None;
        }
        let (cols, rows) = size(args)?;
        let open = OpenTerminalArgs {
            session: session.clone(),
            cols,
            rows,
            command: None,
            shared: false,
            idempotency_key: Client::new_key(),
        };
        let (me, machine) = (self.me.clone(), machine.to_owned());
        let work = async move {
            // Lost answers count once: the key is the same.
            let mut opened = client.call::<OpenTerminal>(&open).await;
            if matches!(opened, Err(CallError::Lost | CallError::TimedOut)) {
                opened = client.call::<OpenTerminal>(&open).await;
            }
            let terminal = opened.ok()?.terminal.id;
            let shell = Shell {
                client,
                session,
                terminal: terminal.clone(),
                output: tokio::sync::Mutex::new(None),
            };
            let machines = me.upgrade()?;
            machines
                .core_shells
                .with(|shells| shells.insert((machine, terminal.clone()), Arc::new(shell)))?;
            Some(Ok(json!({ "id": terminal })))
        };
        Some(work.boxed())
    }
}

fn size(args: &Value) -> Option<(u16, u16)> {
    let side = |name: &str| args[name].as_u64().and_then(|cells| u16::try_from(cells).ok());
    Some((side("cols")?, side("rows")?))
}

fn done<T>(answer: Result<T, CallError>) -> Result<Value, String> {
    answer.map(|_| Value::Null).map_err(|error| error.to_string())
}

impl Shell {
    /// The next output after cursor `after`, or nothing once `wait` is over. The reader keeps the cursor, so its watch
    /// starts there, the first time and after an end.
    async fn read(&self, after: u64, wait: Duration) -> Result<Value, String> {
        let until = Instant::now() + wait;
        let mut output = self.output.lock().await;
        let mut read = ReadOut {
            data: String::new(),
            next: after,
            exited: false,
            exit_code: None,
            truncated: false,
        };
        loop {
            let watch = output.get_or_insert_with(|| {
                self.client
                    .watch_terminal(&*self.session, &*self.terminal, Bytes(after))
            });
            let left = until.saturating_duration_since(Instant::now());
            match tokio::time::timeout(left.min(LOOK), watch.next()).await {
                Ok(Some(WatchItem::Push(TerminalPush::Output(bytes)))) => {
                    read.next = bytes.end().0;
                    read.truncated |= bytes.truncated;
                    read.data = bytes.data;
                    break;
                }
                Ok(Some(WatchItem::Push(TerminalPush::Exit(exit)))) => {
                    read.exited = true;
                    read.exit_code = exit.exit_code.and_then(|code| u32::try_from(code).ok());
                    break;
                }
                Ok(Some(WatchItem::Ended(error))) => {
                    *output = None;
                    let gone = matches!(error.code.as_str(), "terminal_not_found" | "session_deleted");
                    return Err(if gone {
                        shell_pty::CLOSED.to_owned()
                    } else {
                        error.message
                    });
                }
                // Gateway has less than the screen shows: the output starts over.
                Ok(Some(WatchItem::Restarted(_))) => read.truncated = true,
                Ok(Some(_)) => {}
                Ok(None) => {
                    *output = None;
                    return Err(NO_CONNECTION.to_owned());
                }
                // The watch goes on by itself once the connection is back. Until then the tab says why it is still.
                Err(_) if self.client.status() != Status::Up => return Err(NO_CONNECTION.to_owned()),
                Err(_) if left.is_zero() => break,
                Err(_) => {}
            }
        }
        serde_json::to_value(read).map_err(|error| error.to_string())
    }

    /// Types `bytes`, in pieces the server takes, one after the other.
    async fn write(&self, bytes: &[u8]) -> Result<Value, String> {
        let hello = self.client.hello();
        let most = hello.and_then(|hello| usize::try_from(hello.limits.terminal_write_bytes?).ok());
        for piece in bytes.chunks(most.unwrap_or(WRITE).max(1)) {
            let write = WriteTerminalArgs {
                session: self.session.clone(),
                terminal: self.terminal.clone(),
                data: STANDARD.encode(piece),
                idempotency_key: Client::new_key(),
            };
            done(self.client.call::<WriteTerminal>(&write).await)?;
        }
        Ok(Value::Null)
    }

    async fn resize(&self, cols: u16, rows: u16) -> Result<Value, String> {
        let resize = ResizeTerminalArgs {
            session: self.session.clone(),
            terminal: self.terminal.clone(),
            cols,
            rows,
            idempotency_key: Client::new_key(),
        };
        done(self.client.call::<ResizeTerminal>(&resize).await)
    }

    async fn close(&self) -> Result<Value, String> {
        let close = CloseTerminalArgs {
            session: self.session.clone(),
            terminal: self.terminal.clone(),
            idempotency_key: Client::new_key(),
        };
        done(self.client.call::<CloseTerminal>(&close).await)
    }
}

#[cfg(test)]
#[path = "core_shells_tests.rs"]
mod tests;
