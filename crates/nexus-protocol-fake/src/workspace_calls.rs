//! The workspace and terminal operations, and what their subscriptions push.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nexus_protocol::delete_file::DeleteSessionFileArgs;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::terminals::{
    ChangeTerminalArgs, CloseTerminalArgs, ListAgentInputsArgs, ListTerminalsArgs, OpenTerminalArgs,
    ResizeTerminalArgs, TerminalChange, WatchTerminalArgs, WriteTerminalArgs,
};
use nexus_protocol::workspace::{
    Against, ChangedFile, Encoding, GetSessionChangesArgs, GetSessionDiffArgs, GetSessionGitArgs, ListSessionDiffsArgs,
    ListSessionFilesArgs, OpenSessionPullRequestArgs, ReadSessionFileArgs, ReadSessionOutputArgs, RunSessionGitArgs,
    SearchSessionFilesArgs, WatchSessionChangesArgs, WriteSessionFileArgs,
};
use serde_json::{Value, json};

use crate::calls::{Effect, parse, unknown};
use crate::terminals::Terminal;
use crate::workspace::{Ask, Reader, page, total};
use crate::{FakeServer, Follows, Watch, text};

type Answer = Result<Value, ErrorObject>;

/// The most ended commands in one page of `listTerminals`.
const COMMANDS: u32 = 200;

/// A limit's value. The example limits name every one.
pub fn most(limit: Option<u32>) -> u32 {
    limit.unwrap_or(u32::MAX)
}

fn ask<'a>(against: &'a Against, repo: Option<&'a str>, reader: Reader) -> Ask<'a> {
    Ask { against, repo, reader }
}

fn with_next(mut answer: Value, next: Option<String>) -> Value {
    if let Some(next) = next {
        answer["next"] = next.into();
    }
    answer
}

pub(crate) fn decode(data: &str, param: &str) -> Result<Vec<u8>, ErrorObject> {
    let bad = |_| ErrorObject::new("invalid_request", format!("{param} is not base64.")).with_param(param);
    STANDARD.decode(data).map_err(bad)
}

impl FakeServer {
    pub(crate) fn read_workspace(&mut self, name: &str, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let (reader, limits) = (self.reader(), self.limits);
        match name {
            "listSessionFiles" => {
                let args: ListSessionFilesArgs = parse(args)?;
                let workspace = &self.session(&args.session)?.workspace;
                let entries = match args.recursive {
                    true => workspace.list_all(&args.path, reader)?,
                    false => workspace.list(&args.path, reader)?,
                };
                let (entries, next) = page(entries, args.cursor.as_deref(), args.limit, limits.folder_entries)?;
                Ok(with_next(json!({"entries": entries}), next))
            }
            "searchSessionFiles" => {
                let args: SearchSessionFilesArgs = parse(args)?;
                let workspace = &self.session(&args.session)?.workspace;
                let matches = workspace.search(&args.query, &args.by, &args.path, args.case_sensitive, reader)?;
                let (matches, next) = page(matches, args.cursor.as_deref(), args.limit, limits.search_matches)?;
                Ok(with_next(json!({"matches": matches}), next))
            }
            "readSessionFile" => {
                let args: ReadSessionFileArgs = parse(args)?;
                let length = args.length.unwrap_or(u32::MAX).clamp(1, most(limits.file_bytes));
                let workspace = &self.session(&args.session)?.workspace;
                let read = workspace.read(&args.path, args.offset.unwrap_or_default().0, length, reader)?;
                Ok(json!(read))
            }
            "readSessionOutput" => {
                let args: ReadSessionOutputArgs = parse(args)?;
                let length = args.length.unwrap_or(u32::MAX).clamp(1, most(limits.file_bytes));
                let workspace = &self.session(&args.session)?.workspace;
                let read = workspace.read_output(&args.path, args.offset.unwrap_or_default().0, length)?;
                Ok(json!(read))
            }
            "listSessionDiffs" => {
                let args: ListSessionDiffsArgs = parse(args)?;
                self.known_turn(&args.session, &args.against)?;
                let ask = ask(&args.against, args.repo.as_deref(), reader);
                let workspace = &self.session(&args.session)?.workspace;
                let limit = (args.limit, limits.changed_files);
                let (diffs, next) = workspace.diffs(ask, args.cursor.as_deref(), limit, most(limits.diff_bytes))?;
                Ok(with_next(json!({"diffs": diffs}), next))
            }
            "getSessionChanges" => {
                let args: GetSessionChangesArgs = parse(args)?;
                self.known_turn(&args.session, &args.against)?;
                let ask = ask(&args.against, args.repo.as_deref(), reader);
                let files = self.session(&args.session)?.workspace.changes(ask)?;
                let total = total(&files);
                let (files, next) = page(files, args.cursor.as_deref(), args.limit, limits.changed_files)?;
                Ok(with_next(json!({"files": files, "total": total}), next))
            }
            "getSessionDiff" => {
                let args: GetSessionDiffArgs = parse(args)?;
                self.known_turn(&args.session, &args.against)?;
                let workspace = &self.session(&args.session)?.workspace;
                workspace.diff(
                    &args.path,
                    ask(&args.against, args.repo.as_deref(), reader),
                    most(limits.diff_bytes),
                )
            }
            "watchSessionChanges" => {
                let args: WatchSessionChangesArgs = parse(args)?;
                self.known_turn(&args.session, &args.against)?;
                let workspace = &self.session(&args.session)?.workspace;
                workspace.changes(ask(&args.against, args.repo.as_deref(), reader))?;
                let sub = self.new_sub()?;
                after.push(Effect::Changes { sub, args });
                Ok(json!({"sub": sub}))
            }
            "getSessionGit" => {
                let args: GetSessionGitArgs = parse(args)?;
                self.session(&args.session)?.workspace.git(args.repo.as_deref(), reader)
            }
            "listTerminals" => {
                let args: ListTerminalsArgs = parse(args)?;
                self.terminal_page(&args.session, args.cursor.as_deref(), args.limit)
            }
            "listAgentInputs" => {
                let args: ListAgentInputsArgs = parse(args)?;
                let inputs = &self.terminal(&args.session, &args.terminal)?.agent_inputs;
                let inputs: Vec<Value> = inputs.iter().map(|text| json!({"text": text})).collect();
                Ok(json!({"inputs": inputs, "truncated": false}))
            }
            "watchTerminal" => {
                let args: WatchTerminalArgs = parse(args)?;
                let head = self.terminal(&args.session, &args.terminal)?.head();
                if args.after.0 > head {
                    let message = format!("after is past the last byte, {head}.");
                    return Err(ErrorObject::new("invalid_request", message).with_param("after"));
                }
                let sub = self.new_sub()?;
                after.push(Effect::Terminal {
                    sub,
                    session: args.session,
                    terminal: args.terminal,
                    after: args.after.0,
                });
                Ok(json!({"sub": sub, "head": head}))
            }
            _ => Err(unknown(name)),
        }
    }

    pub(crate) fn change_workspace(&mut self, name: &str, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let (at, limits) = (self.now(), self.limits);
        match name {
            "deleteSessionFile" => {
                let args: DeleteSessionFileArgs = parse(args)?;
                let workspace = &mut self.session_mut(&args.session)?.workspace;
                workspace.delete(&args.path, &args.base_sha256)?;
                after.push(Effect::Changed { session: args.session });
                Ok(json!({}))
            }
            "writeSessionFile" => {
                let args: WriteSessionFileArgs = parse(args)?;
                let bytes = match args.encoding {
                    Encoding::Utf8 => args.content.into_bytes(),
                    Encoding::Base64 => decode(&args.content, "content")?,
                    Encoding::Other(_) => {
                        let error = ErrorObject::new("invalid_request", "encoding is utf8 or base64.");
                        return Err(error.with_param("encoding"));
                    }
                };
                let size = bytes.len();
                let workspace = &mut self.session_mut(&args.session)?.workspace;
                let base = args.base_sha256.0.as_deref();
                let sha256 = workspace.write(&args.path, bytes, base, most(limits.file_bytes))?;
                after.push(Effect::Changed { session: args.session });
                Ok(json!({"sha256": sha256, "size": size}))
            }
            "runSessionGit" => {
                let args: RunSessionGitArgs = parse(args)?;
                let workspace = &mut self.session_mut(&args.session)?.workspace;
                workspace.run_git(&args.action, args.repo.as_deref(), &at)?;
                let git = workspace.git(args.repo.as_deref(), Reader::Owner)?;
                after.push(Effect::Changed { session: args.session });
                Ok(git)
            }
            // The fake's git has no remote.
            "openSessionPullRequest" => {
                let args: OpenSessionPullRequestArgs = parse(args)?;
                self.session(&args.session)?;
                let output = "Only a session with its own branch opens a pull request.";
                Err(ErrorObject::new("git_failed", "Git refused the action.").with_detail("output", output.into()))
            }
            "openTerminal" => {
                let args: OpenTerminalArgs = parse(args)?;
                let id = format!("tm_{}", self.terminal_counter);
                let session = self.session_mut(&args.session)?;
                let open = session.terminals.iter().filter(|terminal| terminal.is_open()).count();
                if open >= most(limits.terminals) as usize {
                    return Err(ErrorObject::new(
                        "terminal_limit",
                        "The session has too many open terminals.",
                    ));
                }
                let kind = if args.shared { "command" } else { "shell" };
                let mut terminal = Terminal::new(&id, kind, "running", (args.cols, args.rows), &at);
                terminal.opened(args.command.as_deref());
                let view = terminal.view();
                session.terminals.push(terminal);
                self.terminal_counter += 1;
                Ok(json!({"terminal": view}))
            }
            "writeTerminal" => {
                let args: WriteTerminalArgs = parse(args)?;
                let bytes = decode(&args.data, "data")?;
                self.terminal(&args.session, &args.terminal)?.running()?;
                let most = most(limits.terminal_write_bytes);
                if bytes.len() > most as usize {
                    let message = format!("A write holds at most {most} bytes.");
                    return Err(ErrorObject::new("invalid_request", message).with_param("data"));
                }
                after.push(Effect::Print {
                    session: args.session,
                    terminal: args.terminal,
                    bytes,
                });
                Ok(json!({}))
            }
            "resizeTerminal" => {
                let args: ResizeTerminalArgs = parse(args)?;
                let terminal = self.terminal(&args.session, &args.terminal)?;
                terminal.running()?.resize(args.cols, args.rows);
                Ok(json!({}))
            }
            "closeTerminal" => {
                let args: CloseTerminalArgs = parse(args)?;
                let terminal = self.terminal(&args.session, &args.terminal)?;
                if terminal.is_ended_command() {
                    terminal.off_the_list = true;
                    return Ok(json!({}));
                }
                terminal.end("interrupted", None, &at);
                let exit = terminal.exit();
                let session = self.session_mut(&args.session)?;
                session.terminals.retain(|terminal| terminal.id != args.terminal);
                after.push(Effect::Exit {
                    session: args.session,
                    exit,
                });
                Ok(json!({}))
            }
            "changeTerminal" => {
                let args: ChangeTerminalArgs = parse(args)?;
                let id = format!("tm_{}", self.terminal_counter);
                let terminal = self.terminal(&args.session, &args.terminal)?;
                if let TerminalChange::AskAgain { command } = &args.change {
                    let again = terminal.ask_again(&id, command.as_deref(), &at)?;
                    let view = again.view();
                    self.session_mut(&args.session)?.terminals.push(again);
                    self.terminal_counter += 1;
                    return Ok(json!({"terminal": view}));
                }
                terminal.change(&args.change, &at)?;
                let (view, ended, exit) = (terminal.view(), !terminal.is_open(), terminal.exit());
                if ended {
                    after.push(Effect::Exit {
                        session: args.session,
                        exit,
                    });
                }
                Ok(json!({"terminal": view}))
            }
            _ => Err(unknown(name)),
        }
    }

    fn terminal(&mut self, session: &str, id: &str) -> Result<&mut Terminal, ErrorObject> {
        let terminals = &mut self.session_mut(session)?.terminals;
        let found = terminals.iter_mut().find(|terminal| terminal.id == id);
        found.ok_or_else(|| {
            let message = format!("No terminal {id} in this session.");
            ErrorObject::new("terminal_not_found", message).with_param("terminal")
        })
    }

    /// The fake compares with the last commit when `against` names a turn, but the turn must exist.
    fn known_turn(&self, session: &str, against: &Against) -> Result<(), ErrorObject> {
        match against {
            Against::Turn { turn } => self.turn_page(session, turn, 0).map(|_| ()),
            _ => self.session(session).map(|_| ()),
        }
    }

    /// What a scenario makes the engine do in a session, other than store an event.
    pub(crate) fn act(&mut self, emit: &Value) {
        let (session, at) = (text(emit, "session"), self.now());
        if let Some(file) = emit.get("file") {
            if let Ok(state) = self.session_mut(&session) {
                let content = file.get("text").and_then(Value::as_str);
                state.workspace.agent_writes(&text(file, "path"), content);
            }
            self.changed(&session);
        } else if let Some(print) = emit.get("print") {
            let bytes = match print.get("base64").and_then(Value::as_str) {
                Some(data) => STANDARD.decode(data).unwrap_or_default(),
                None => text(print, "text").into_bytes(),
            };
            self.print(&session, &text(print, "terminal"), &bytes);
        } else if let Some(exit) = emit.get("exit") {
            let code = exit.get("exitCode").and_then(Value::as_i64);
            let code = code.and_then(|code| i32::try_from(code).ok());
            let Ok(terminal) = self.terminal(&session, &text(exit, "terminal")) else {
                return;
            };
            terminal.end(if code == Some(0) { "completed" } else { "failed" }, code, &at);
            let exit = terminal.exit();
            self.exited(&session, &exit);
        } else if let Some(note) = emit.get("note") {
            self.memory.agent_writes(note, &at);
        } else if let Some(ui) = emit.get("ui") {
            self.ask_app(&session, ui);
        } else if let Some(request) = emit.get("request") {
            self.agent_asks(&session, request.clone(), None);
        } else if let Some(run) = emit.get("runs") {
            self.agent_runs(&session, run);
        }
    }

    pub(crate) fn start_changes(&mut self, sub: u32, args: WatchSessionChangesArgs) {
        let session = args.session.clone();
        let watch = Watch {
            session: session.clone(),
            follows: Follows::Changes {
                args,
                sent: Vec::new(),
                git: Value::Null,
            },
            read: 0,
        };
        self.watches.insert(sub, watch);
        self.send_changes(sub, &session);
    }

    /// What a watch of changes shows now: the list, and git's state without what is not committed. Then if both are what
    /// it sent last. `None`: another watch, or a session that is gone.
    fn watched_changes(&self, sub: u32) -> Option<(Vec<ChangedFile>, Value, bool)> {
        let Follows::Changes { args, sent, git: said } = &self.watches.get(&sub)?.follows else {
            return None;
        };
        let workspace = &self.session(&args.session).ok()?.workspace;
        let (repo, reader) = (args.repo.as_deref(), self.reader());
        let now = workspace.changes(ask(&args.against, repo, reader)).ok()?;
        let git = workspace.git(repo, reader).ok()?;
        let git = json!([git["branch"], git["branches"], git["commits"]]);
        let same = now == *sent && git == *said;
        Some((now, git, same))
    }

    /// Sends the list again to each watch whose list differs now, or whose folder has another state of git.
    pub(crate) fn changed(&mut self, session: &str) {
        let watches = self.subs(session, |follows| matches!(follows, Follows::Changes { .. }));
        for sub in watches {
            if self.watched_changes(sub).is_some_and(|(.., same)| !same) {
                self.send_changes(sub, session);
            }
        }
    }

    fn send_changes(&mut self, sub: u32, session: &str) {
        let Some((files, now, _)) = self.watched_changes(sub) else {
            return;
        };
        let total = total(&files);
        if let Some(Watch {
            follows: Follows::Changes { sent, git, .. },
            ..
        }) = self.watches.get_mut(&sub)
        {
            sent.clone_from(&files);
            *git = now;
        }
        let size = most(self.limits.changed_files).max(1) as usize;
        let pages = files.len().div_ceil(size).max(1);
        for index in 0..pages {
            let files: Vec<_> = files.iter().skip(index * size).take(size).collect();
            let (reset, more) = (index == 0, index + 1 < pages);
            let payload = json!({"session": session, "reset": reset, "more": more, "files": files, "total": total});
            if !self.send_to(sub, "sessionChanges", payload, None) {
                return;
            }
        }
    }

    pub(crate) fn start_terminal(&mut self, sub: u32, session: String, id: &str, after: u64) {
        let size = most(self.limits.terminal_output_bytes);
        let Ok(terminal) = self.terminal(&session, id) else {
            return;
        };
        let (output, open, exit) = (terminal.output(after, size), terminal.is_open(), terminal.exit());
        let watch = Watch {
            session: session.clone(),
            follows: Follows::Terminal(id.to_owned()),
            read: 0,
        };
        self.watches.insert(sub, watch);
        for payload in output {
            if !self.send_to(sub, "terminalOutput", payload, None) {
                return;
            }
        }
        if !open {
            self.end_terminal_watch(sub, &exit);
        }
    }

    pub(crate) fn print(&mut self, session: &str, id: &str, bytes: &[u8]) {
        let (kept, size) = (
            most(self.limits.terminal_kept_bytes),
            most(self.limits.terminal_output_bytes),
        );
        let Ok(terminal) = self.terminal(session, id) else {
            return;
        };
        let before = terminal.head();
        terminal.print(bytes, kept);
        let output = terminal.output(before, size);
        for sub in self.subs(session, |follows| *follows == Follows::Terminal(id.to_owned())) {
            for payload in &output {
                if !self.send_to(sub, "terminalOutput", payload.clone(), None) {
                    break;
                }
            }
        }
    }

    pub(crate) fn exited(&mut self, session: &str, exit: &Value) {
        let id = text(exit, "terminal");
        for sub in self.subs(session, |follows| *follows == Follows::Terminal(id.clone())) {
            self.end_terminal_watch(sub, exit);
        }
    }

    fn end_terminal_watch(&mut self, sub: u32, exit: &Value) {
        if self.send_to(sub, "terminalExit", exit.clone(), None) {
            self.watches.remove(&sub);
        }
    }

    pub(crate) fn terminal_page(&self, session: &str, cursor: Option<&str>, limit: Option<u32>) -> Answer {
        let terminals = &self.session(session)?.terminals;
        let older = match cursor {
            None => terminals.len(),
            Some(cursor) => terminals.iter().position(|one| one.id == cursor).ok_or_else(|| {
                ErrorObject::new("invalid_request", "cursor is not from an earlier page.").with_param("cursor")
            })?,
        };
        let listed = || terminals[..older].iter().filter(|terminal| !terminal.off_the_list);
        let ended: Vec<&str> = listed()
            .filter(|terminal| terminal.is_ended_command())
            .map(|terminal| terminal.id.as_str())
            .collect();
        let most = limit.unwrap_or(COMMANDS).clamp(1, COMMANDS) as usize;
        let page = &ended[ended.len().saturating_sub(most)..];
        let shown = listed().filter(|terminal| match terminal.is_ended_command() {
            true => page.contains(&terminal.id.as_str()),
            false => cursor.is_none(),
        });
        let terminals: Vec<Value> = shown.map(Terminal::view).collect();
        let next = (page.len() < ended.len()).then(|| page[0].to_owned());
        Ok(with_next(json!({"terminals": terminals}), next))
    }
}
