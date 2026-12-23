//! A session's terminals: the person's own shells there ([`nexus_workbench::shell_pty`]). The app's own service has
//! none, because the app runs its own. The commands that the agent and the person share are not here yet.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use nexus_protocol::args::{Empty, SessionArgs};
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops::{self, Operation};
use nexus_protocol::terminals::{
    ChangeTerminalArgs, CloseTerminalArgs, ListTerminalsAnswer, OpenTerminalArgs, ResizeTerminalArgs, TerminalAnswer,
    TerminalChange, TerminalExit, TerminalOutput, WatchTerminalAnswer, WatchTerminalArgs, WriteTerminalArgs,
};
use nexus_protocol::wire::Bytes;
use nexus_workbench::session_feed::Moved;
use nexus_workbench::shell_pty::Shells;
use nexus_workbench::shell_pty::session::{Next, Refusal};
use tokio::sync::broadcast::{self, error::RecvError};

use super::calls::{Answer, Client, args, failed, ok, read};
use super::watch::{Over, Pushes};
use super::workspace::{most, still_there};

/// A program that reads no keys keeps `writeTerminal` waiting. Its output then goes on after this long.
const HOLD: Duration = Duration::from_millis(250);

fn refused(refusal: Refusal) -> ErrorObject {
    let terminal = |code: &str, message: &str| ErrorObject::new(code, message).with_param("terminal");
    match refusal {
        Refusal::Gone => terminal("terminal_not_found", "The session has no such terminal."),
        Refusal::Ended => terminal("terminal_wrong_state", "The terminal ended."),
        Refusal::Full => ErrorObject::new("terminal_limit", "The session has too many open terminals."),
        Refusal::Failed(reason) => failed(reason),
    }
}

/// Runs `work` off the async threads: a shell can keep it waiting.
async fn on<T: Send + 'static>(
    shells: &Shells,
    work: impl FnOnce(&Shells) -> Result<T, Refusal> + Send + 'static,
) -> Answer<T> {
    let shells = shells.clone();
    let done = nexus_task::spawn_blocking(move || work(&shells)).await;
    done.map_err(|error| failed(error.to_string()))?.map_err(refused)
}

impl Client {
    fn shells(&self, call: &str) -> Answer<&Shells> {
        let none = || ErrorObject::new("unknown_call", format!("This Nexus host does not offer {call}."));
        self.server.shells.as_ref().ok_or_else(none)
    }

    pub(super) async fn terminals(&self, call: Call) -> Answer {
        let shells = self.shells(&call.call)?;
        let SessionArgs { session } = args::<ops::ListTerminals>(call.args)?;
        self.held(&session).await?;
        let terminals = on(shells, move |shells| Ok(shells.terminals(&session))).await?;
        ok::<ops::ListTerminals>(&ListTerminalsAnswer { terminals })
    }

    /// The calls that change a terminal.
    pub(super) async fn terminal(&self, call: Call) -> Answer {
        let shells = self.shells(&call.call)?;
        match call.call.as_str() {
            name if name == ops::OpenTerminal::INFO.name => {
                let OpenTerminalArgs {
                    session, cols, rows, ..
                } = args::<ops::OpenTerminal>(call.args)?;
                self.held(&session).await?;
                let id = session.clone();
                let folder = read(self.workbench(), move |workbench| workbench.folder(&id).map_err(failed)).await?;
                let open = most(self.limits.terminals) as usize;
                let opened = on(shells, move |shells| {
                    shells.open_terminal(&session, folder, (cols, rows), open)
                });
                ok::<ops::OpenTerminal>(&TerminalAnswer {
                    terminal: opened.await?,
                })
            }
            name if name == ops::WriteTerminal::INFO.name => {
                let WriteTerminalArgs {
                    session,
                    terminal,
                    data,
                    ..
                } = args::<ops::WriteTerminal>(call.args)?;
                self.held(&session).await?;
                let wrong = |message: String| ErrorObject::new("invalid_request", message).with_param("data");
                let keys = STANDARD
                    .decode(data)
                    .map_err(|_| wrong("data is not base64.".to_owned()))?;
                let largest = most(self.limits.terminal_write_bytes);
                if keys.len() > largest as usize {
                    return Err(wrong(format!("data is over {largest} bytes: send it in pieces.")));
                }
                on(shells, move |shells| shells.write_terminal(&session, &terminal, &keys)).await?;
                ok::<ops::WriteTerminal>(&Empty {})
            }
            name if name == ops::ResizeTerminal::INFO.name => {
                let ResizeTerminalArgs {
                    session,
                    terminal,
                    cols,
                    rows,
                    ..
                } = args::<ops::ResizeTerminal>(call.args)?;
                self.held(&session).await?;
                on(shells, move |shells| {
                    shells.resize_terminal(&session, &terminal, cols, rows)
                })
                .await?;
                ok::<ops::ResizeTerminal>(&Empty {})
            }
            name if name == ops::ChangeTerminal::INFO.name => {
                let ChangeTerminalArgs {
                    session,
                    terminal,
                    change,
                    ..
                } = args::<ops::ChangeTerminal>(call.args)?;
                self.held(&session).await?;
                let changed = on(shells, move |shells| match change {
                    TerminalChange::Rename { title } => shells.rename_terminal(&session, &terminal, &title).map(Some),
                    _ => shells.terminal(&session, &terminal).map(|_| None),
                });
                let terminal = changed.await?.ok_or_else(|| {
                    let message = "Only a command that the agent shares takes this change.";
                    ErrorObject::new("terminal_wrong_state", message).with_param("terminal")
                })?;
                ok::<ops::ChangeTerminal>(&TerminalAnswer { terminal })
            }
            _ => {
                let CloseTerminalArgs { session, terminal, .. } = args::<ops::CloseTerminal>(call.args)?;
                self.held(&session).await?;
                on(shells, move |shells| shells.close_terminal(&session, &terminal)).await?;
                ok::<ops::CloseTerminal>(&Empty {})
            }
        }
    }

    /// A deleted session's shells end with it: no app could reach them again.
    pub(super) async fn close_terminals(&self, session: String) {
        let Some(shells) = &self.server.shells else { return };
        let closed = on(shells, move |shells| {
            shells.close_all_in(&session);
            Ok(())
        });
        if let Err(error) = closed.await {
            eprintln!("nexus-host: closing a deleted session's shells: {}", error.message);
        }
    }
}

/// The subscription of `watchTerminal`. The output waits with the terminal, so a slow app gets it in larger pieces.
pub(super) async fn watch(
    client: &Client,
    call: Call,
    pushes: &Pushes,
    mut moves: broadcast::Receiver<Moved>,
) -> Result<(), Over> {
    let Call { id, args: given, call } = call;
    let opened = async {
        client.reachable()?;
        let shells = client.shells(&call)?;
        let WatchTerminalArgs {
            session,
            terminal,
            after,
        } = args::<ops::WatchTerminal>(given)?;
        client.held(&session).await?;
        let follow = shells.follow(&session, &terminal).map_err(refused)?;
        let head = follow.head();
        if after.0 > head {
            let message = format!("after is past the terminal's last byte, {head}.");
            return Err(ErrorObject::new("invalid_request", message).with_param("after"));
        }
        Ok::<_, ErrorObject>((session, terminal, follow, after.0, head))
    };
    let (session, terminal, mut follow, mut after, head) = match opened.await {
        Ok(opened) => opened,
        Err(error) => return pushes.answer(id, Err(error)).await,
    };
    let answer = WatchTerminalAnswer {
        sub: pushes.sub,
        head: Bytes(head),
    };
    pushes.answer(id, ok::<ops::WatchTerminal>(&answer)).await?;
    let largest = most(client.limits.terminal_output_bytes) as usize;
    loop {
        match follow.next(after, largest) {
            Next::Output { at, bytes, truncated } => {
                after = at + bytes.len() as u64;
                let _ = tokio::time::timeout(HOLD, client.running.answered_in_terminal(&terminal)).await;
                let output = TerminalOutput {
                    terminal: terminal.clone(),
                    at: Bytes(at),
                    data: STANDARD.encode(bytes),
                    truncated,
                };
                pushes.send("terminalOutput", &output).await?;
            }
            Next::Exit(exit_code) => {
                let _ = tokio::time::timeout(HOLD, client.running.answered_in_terminal(&terminal)).await;
                // A deleted session closes its shells.
                if let Err(error) = still_there(client, &session).await {
                    return Err(pushes.end(error).await);
                }
                let exit = TerminalExit { terminal, exit_code };
                return Err(pushes.last("terminalExit", &exit).await);
            }
            Next::Nothing => loop {
                tokio::select! {
                    () = follow.moved() => break,
                    now = moves.recv() => match now {
                        Ok(Moved::Session(id)) if id != session => {}
                        Ok(Moved::Text(_)) => {}
                        Ok(Moved::Session(_) | Moved::Every) | Err(RecvError::Lagged(_)) => {
                            if let Err(error) = still_there(client, &session).await {
                                return Err(pushes.end(error).await);
                            }
                        }
                        Err(RecvError::Closed) => return Err(Over),
                    },
                }
            },
        }
    }
}
