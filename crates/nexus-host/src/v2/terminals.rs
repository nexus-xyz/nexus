//! A session's terminals: the person's own shells there ([`nexus_workbench::shell_pty`]), and the commands that the
//! agent and the person share ([`nexus_workbench::terminal`]). An agent sees only what is shared.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use nexus_protocol::args::{Empty, SessionArgs, WatchAnswer};
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops::{self, Operation};
use nexus_protocol::terminals::{
    ChangeTerminalArgs, CloseTerminalArgs, ListAgentInputsArgs, ListTerminalsAnswer, ListTerminalsArgs,
    OpenTerminalArgs, ResizeTerminalArgs, Terminal, TerminalAnswer, TerminalChange, TerminalExit, TerminalOutput,
    TerminalsChanged, WatchTerminalAnswer, WatchTerminalArgs, WriteTerminalArgs,
};
use nexus_protocol::wire::{Bytes, Time};
use nexus_workbench::session_feed::Moved;
use nexus_workbench::shell_pty::session::{Next, Refusal};
use nexus_workbench::shell_pty::{self, Shells};
use nexus_workbench::{Workbench, terminal};
use tokio::sync::broadcast::{self, error::RecvError};

use super::calls::{Answer, Client, args, failed, ok, read};
use super::watch::{Over, Pushes};
use super::workspace::{most, still_there};

/// A program that reads no keys keeps `writeTerminal` waiting. Its output then goes on after this long.
const HOLD: Duration = Duration::from_millis(250);
/// A watch on the list looks at least this often.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// When `time` was. As text, `05Z` sorts after `05.001Z`: a time on a whole second has no fraction.
pub(super) fn moment(time: &Time) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    chrono::DateTime::parse_from_rfc3339(&time.0).ok()
}

fn refused(refusal: Refusal) -> ErrorObject {
    let terminal = |code: &str, message: &str| ErrorObject::new(code, message).with_param("terminal");
    match refusal {
        Refusal::Gone => terminal("terminal_not_found", "The session has no such terminal."),
        Refusal::Ended => terminal("terminal_wrong_state", "The terminal ended."),
        Refusal::State(reason) => terminal("terminal_wrong_state", &reason),
        Refusal::Argument(reason) => ErrorObject::new("invalid_request", reason),
        Refusal::Full => ErrorObject::new("terminal_limit", "The session has too many open terminals."),
        Refusal::Failed(reason) => failed(reason),
    }
}

/// Which of the two kinds a terminal is of.
#[derive(Clone)]
enum Place {
    Shell(Shells),
    Command,
}

/// One app that follows a terminal.
enum Follow {
    Shell(shell_pty::session::Follow),
    Command(terminal::session::Follow),
}

impl Follow {
    fn head(&self) -> u64 {
        match self {
            Follow::Shell(follow) => follow.head(),
            Follow::Command(follow) => follow.head(),
        }
    }

    fn next(&mut self, after: u64, most: usize) -> Next {
        match self {
            Follow::Shell(follow) => follow.next(after, most),
            Follow::Command(follow) => follow.next(after, most),
        }
    }

    async fn moved(&mut self) {
        match self {
            Follow::Shell(follow) => follow.moved().await,
            Follow::Command(follow) => follow.moved().await,
        }
    }
}

/// A session's terminals of both kinds, the oldest first.
fn in_order(mut shells: Vec<Terminal>, commands: Vec<Terminal>) -> Vec<Terminal> {
    shells.extend(commands);
    shells.sort_by_cached_key(|terminal| moment(&terminal.created_at));
    shells
}

/// The session whose list of terminals the call changes. Its watches look again once the call has its answer.
pub(super) fn relists(call: &Call) -> Option<String> {
    let names = [
        ops::OpenTerminal::INFO.name,
        ops::ChangeTerminal::INFO.name,
        ops::CloseTerminal::INFO.name,
    ];
    let session = call
        .args
        .get("session")
        .filter(|_| names.contains(&call.call.as_str()))?;
    session.as_str().map(str::to_owned)
}

impl Client {
    /// Whether this host has any terminals.
    fn has_terminals(&self, call: &str) -> Answer<()> {
        match self.server.shells.is_some() || self.workbench().shares_commands() {
            true => Ok(()),
            false => Err(ErrorObject::new(
                "unknown_call",
                format!("This Nexus host does not offer {call}."),
            )),
        }
    }

    /// Whether the app may use the session's terminals. The shells that an update closed are open from here on.
    async fn held_here(&self, session: &str) -> Answer<()> {
        self.held(session).await?;
        self.bring_back(session).await
    }

    async fn bring_back(&self, session: &str) -> Answer<()> {
        let shells = self.server.shells.clone();
        let Some(shells) = shells.filter(|shells| shells.may_come_back(session)) else {
            return Ok(());
        };
        let session = session.to_owned();
        self.on(move |workbench| {
            shells.come_back(&session, || workbench.is_the_signed_ins(&session));
            Ok(())
        })
        .await
    }

    /// Runs `work` off the async threads: the store, a shell or a program can keep it waiting.
    async fn on<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Workbench) -> Result<T, Refusal> + Send + 'static,
    ) -> Answer<T> {
        read(self.workbench(), move |workbench| work(workbench).map_err(refused)).await
    }

    fn place(&self, session: &str, terminal: &str) -> Place {
        let shells = self.server.shells.clone();
        match shells.filter(|shells| shells.has_terminal(session, terminal)) {
            Some(shells) => Place::Shell(shells),
            None => Place::Command,
        }
    }

    pub(super) async fn terminals(&self, call: Call) -> Answer {
        self.has_terminals(&call.call)?;
        let ListTerminalsArgs { session, cursor, limit } = args::<ops::ListTerminals>(call.args)?;
        self.held_here(&session).await?;
        let shells = self.server.shells.clone();
        let page = read(self.workbench(), move |workbench| {
            let commands = workbench.session_commands(&session, cursor.as_deref(), limit);
            let (commands, next) = commands.map_err(|refusal| match refusal {
                Refusal::Gone => {
                    ErrorObject::new("invalid_request", "cursor is not the next of a page.").with_param("cursor")
                }
                refusal => refused(refusal),
            })?;
            let shells = shells.filter(|_| cursor.is_none());
            let shells = shells.map_or_else(Vec::new, |shells| shells.terminals(&session));
            Ok(ListTerminalsAnswer {
                terminals: in_order(shells, commands),
                next,
            })
        });
        ok::<ops::ListTerminals>(&page.await?)
    }

    pub(super) async fn agent_inputs(&self, call: Call) -> Answer {
        self.has_terminals(&call.call)?;
        let ListAgentInputsArgs { session, terminal } = args::<ops::ListAgentInputs>(call.args)?;
        self.held_here(&session).await?;
        let place = self.place(&session, &terminal);
        let inputs = self.on(move |workbench| match place {
            Place::Shell(_) => Err(Refusal::State(
                "The agent cannot type in the person's own shell.".to_owned(),
            )),
            Place::Command => workbench.agent_inputs(&session, &terminal),
        });
        ok::<ops::ListAgentInputs>(&inputs.await?)
    }

    async fn open(&self, args: OpenTerminalArgs) -> Answer<Terminal> {
        let OpenTerminalArgs {
            session,
            cols,
            rows,
            command,
            shared,
            ..
        } = args;
        let wrong = |name: &str, message: &str| ErrorObject::new("invalid_request", message).with_param(name);
        if command.as_deref().is_some_and(|command| command.trim().is_empty()) {
            return Err(wrong("command", "command has no text."));
        }
        if shared {
            if !self.workbench().shares_commands() {
                return Err(wrong("shared", "This Nexus host's agents share no terminals."));
            }
            let opened = self
                .workbench()
                .open_command(&session, (cols, rows), command.as_deref());
            return opened.await.map_err(refused);
        }
        let Some(shells) = self.server.shells.clone() else {
            return Err(wrong("shared", "This Nexus host opens only shared terminals."));
        };
        let open = most(self.limits.terminals) as usize;
        read(self.workbench(), move |workbench| {
            let folder = workbench.folder(&session).map_err(failed)?;
            let opened = shells.open_terminal(&session, folder, (cols, rows), command, open);
            opened.map_err(refused)
        })
        .await
    }

    /// The first page of the session's terminals, and nothing about the ones on other pages.
    async fn listed(&self, session: &str) -> Answer<Vec<Terminal>> {
        // A watch on the list goes on while the person signs in.
        self.bring_back(session).await?;
        let (session, shells) = (session.to_owned(), self.server.shells.clone());
        read(self.workbench(), move |workbench| {
            let (commands, _) = workbench.session_commands(&session, None, None).map_err(refused)?;
            Ok(in_order(
                shells.map_or_else(Vec::new, |shells| shells.terminals(&session)),
                commands,
            ))
        })
        .await
    }

    async fn change(&self, args: ChangeTerminalArgs) -> Answer<Terminal> {
        let ChangeTerminalArgs {
            session,
            terminal,
            change,
            ..
        } = args;
        let shells = match self.place(&session, &terminal) {
            Place::Shell(shells) => shells,
            Place::Command => {
                let changed = self.workbench().change_command(&session, &terminal, change);
                return changed.await.map_err(refused);
            }
        };
        let changed = match change {
            TerminalChange::Rename { title } => shells.rename_terminal(&session, &terminal, &title),
            _ => Err(Refusal::State(
                "Only a command that the agent shares takes this change.".to_owned(),
            )),
        };
        changed.map_err(refused)
    }

    /// The calls that change a terminal.
    pub(super) async fn terminal(&self, call: Call) -> Answer {
        self.has_terminals(&call.call)?;
        match call.call.as_str() {
            name if name == ops::OpenTerminal::INFO.name => {
                let args = args::<ops::OpenTerminal>(call.args)?;
                self.held_here(&args.session).await?;
                let terminal = self.open(args).await?;
                ok::<ops::OpenTerminal>(&TerminalAnswer { terminal })
            }
            name if name == ops::WriteTerminal::INFO.name => {
                let WriteTerminalArgs {
                    session,
                    terminal,
                    data,
                    ..
                } = args::<ops::WriteTerminal>(call.args)?;
                self.held_here(&session).await?;
                let wrong = |message: String| ErrorObject::new("invalid_request", message).with_param("data");
                let keys = STANDARD
                    .decode(data)
                    .map_err(|_| wrong("data is not base64.".to_owned()))?;
                let largest = most(self.limits.terminal_write_bytes);
                if keys.len() > largest as usize {
                    return Err(wrong(format!("data is over {largest} bytes: send it in pieces.")));
                }
                let place = self.place(&session, &terminal);
                self.on(move |workbench| match place {
                    Place::Shell(shells) => shells.write_terminal(&session, &terminal, &keys),
                    Place::Command => workbench.write_command(&session, &terminal, &keys),
                })
                .await?;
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
                self.held_here(&session).await?;
                let place = self.place(&session, &terminal);
                self.on(move |workbench| match place {
                    Place::Shell(shells) => shells.resize_terminal(&session, &terminal, cols, rows),
                    Place::Command => workbench.resize_command(&session, &terminal, cols, rows),
                })
                .await?;
                ok::<ops::ResizeTerminal>(&Empty {})
            }
            name if name == ops::ChangeTerminal::INFO.name => {
                let args = args::<ops::ChangeTerminal>(call.args)?;
                self.held_here(&args.session).await?;
                let terminal = self.change(args).await?;
                ok::<ops::ChangeTerminal>(&TerminalAnswer { terminal })
            }
            _ => {
                let CloseTerminalArgs { session, terminal, .. } = args::<ops::CloseTerminal>(call.args)?;
                self.held_here(&session).await?;
                match self.place(&session, &terminal) {
                    Place::Shell(shells) => {
                        self.on(move |_| shells.close_terminal(&session, &terminal)).await?;
                    }
                    Place::Command => {
                        let closed = self.workbench().close_command(&session, &terminal);
                        closed.await.map_err(refused)?;
                    }
                }
                ok::<ops::CloseTerminal>(&Empty {})
            }
        }
    }

    /// A deleted session's shells end with it: no app could reach them again.
    pub(super) async fn close_terminals(&self, session: String) {
        let Some(shells) = &self.server.shells else { return };
        let shells = shells.clone();
        let closed = self.on(move |_| {
            shells.close_all_in(&session);
            Ok(())
        });
        if let Err(error) = closed.await {
            eprintln!("nexus-host: closing a deleted session's shells: {}", error.message);
        }
    }
}

/// The subscription of `watchTerminals`. Nothing says when a shell starts or ends a job, so it also looks by itself.
pub(super) async fn watch_list(
    client: &Client,
    call: Call,
    pushes: &Pushes,
    mut moves: broadcast::Receiver<Moved>,
) -> Result<(), Over> {
    let Call { id, args: given, call } = call;
    let opened = async {
        client.reachable()?;
        client.has_terminals(&call)?;
        let SessionArgs { session } = args::<ops::WatchTerminals>(given)?;
        client.held_here(&session).await?;
        let now = client.listed(&session).await?;
        Ok::<_, ErrorObject>((session, now))
    };
    let (session, mut now) = match opened.await {
        Ok(opened) => opened,
        Err(error) => return pushes.answer(id, Err(error)).await,
    };
    let answer = ok::<ops::WatchTerminals>(&WatchAnswer { sub: pushes.sub });
    pushes.answer(id, answer).await?;
    let mut shown: HashMap<String, Terminal> = HashMap::new();
    let mut reset = true;
    loop {
        let here: HashSet<&str> = now.iter().map(|terminal| terminal.id.as_str()).collect();
        let gone = shown.keys().filter(|id| !here.contains(id.as_str()));
        let mut removed: Vec<String> = gone.cloned().collect();
        removed.sort();
        shown.retain(|id, _| !removed.contains(id));
        let changed: Vec<Terminal> = now.into_iter().filter(|now| differs(shown.get(&now.id), now)).collect();
        shown.extend(changed.iter().map(|terminal| (terminal.id.clone(), terminal.clone())));
        if reset || !changed.is_empty() || !removed.is_empty() {
            let push = TerminalsChanged {
                session: session.clone(),
                reset,
                more: false,
                terminals: changed,
                removed,
            };
            pushes.send("terminalsChanged", &push).await?;
            reset = false;
        }
        looks_again(&mut moves, &session).await?;
        if let Err(error) = still_there(client, &session).await {
            return Err(pushes.end(error).await);
        }
        now = match client.listed(&session).await {
            Ok(now) => now,
            Err(error) => return Err(pushes.end(error).await),
        };
    }
}

/// Whether the app must hear of it. A shell that prints is the news of `watchTerminal`.
fn differs(shown: Option<&Terminal>, now: &Terminal) -> bool {
    shown.is_none_or(|shown| {
        let shown = Terminal {
            head: now.head,
            ..shown.clone()
        };
        shown != *now
    })
}

/// Waits until the session moved, or for a moment.
async fn looks_again(moves: &mut broadcast::Receiver<Moved>, session: &str) -> Result<(), Over> {
    let moved = async {
        loop {
            match moves.recv().await {
                Ok(Moved::Session(id)) if id == session => return Ok(()),
                Ok(Moved::Every) | Err(RecvError::Lagged(_)) => return Ok(()),
                Ok(_) => {}
                Err(RecvError::Closed) => return Err(Over),
            }
        }
    };
    tokio::time::timeout(LOOK_EVERY, moved).await.unwrap_or(Ok(()))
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
        client.has_terminals(&call)?;
        let WatchTerminalArgs {
            session,
            terminal,
            after,
        } = args::<ops::WatchTerminal>(given)?;
        client.held_here(&session).await?;
        let follow = match client.place(&session, &terminal) {
            Place::Shell(shells) => shells.follow(&session, &terminal).map(Follow::Shell),
            Place::Command => client
                .workbench()
                .follow_command(&session, &terminal)
                .map(Follow::Command),
        };
        let follow = follow.map_err(refused)?;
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
                        Ok(Moved::Text(_) | Moved::Projects | Moved::Clone) => {}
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
