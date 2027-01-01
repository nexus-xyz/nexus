//! The run's side of phone control for `nexus agy`: what agy waits on, read from its conversation database, and the
//! terminal's input. It is the run's [`Performer`]: a phone's message is typed into agy's prompt box, Stop presses Esc
//! and waits until the database shows the turn ended, and an approval presses the key the person would press in agy's
//! dialog: `1` (allow once) or Esc (deny, which also ends agy's turn).
//!
//! The person at the computer and the phone see each approval at once, and the first answer counts. Once the person
//! presses a key in the dialog, the phone's answer waits for theirs, and the step's new status closes the approval.
//!
//! agy may ask whether it trusts the folder before its session starts, and Enter would answer that. Nothing agy writes
//! says it has passed that question, so the phone sends only once agy wrote a prompt during this run.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use nexus_workbench::antigravity_steps::{self, Status, live};
use nexus_workbench::event::{Decision, WbEvent};
use nexus_workbench::session_sync::control::{Action, notices};
use nexus_workbench::session_sync::control_loop::Performer;
use serde_json::Value;
use tokio::sync::{mpsc::UnboundedSender, watch};

use crate::agent_pty::Relay;
use crate::agent_pty::keys::Keys;
use crate::session_log::Performed;

/// How often the run reads the conversation while it runs.
const PASS: Duration = Duration::from_millis(250);
/// How long the terminal takes a paste before its Enter, and an Esc before the next key.
const SETTLE: Duration = Duration::from_millis(100);
/// How long Stop waits for agy to end the turn after Esc.
const STOPPING: Duration = Duration::from_secs(5);
/// How often Stop reads the conversation meanwhile.
const STOP_POLL: Duration = Duration::from_millis(100);

/// agy's dialog key for "Yes" (allow once). Its first choice in every approval dialog.
const ALLOW: &[u8] = b"1";
/// Esc: cancels agy's dialog, or its turn.
const ESC: &[u8] = b"\x1b";

const WITHDRAWN: &str = "That request was already answered, or Antigravity withdrew it.";
const ANSWERING: &str = "Someone is answering this request at the computer.";
const EARLIER: &str = "Antigravity asks about an earlier request first. Answer that one.";
const ENDED: &str = "The terminal session has ended.";
const STARTING: &str =
    "Antigravity may still be asking about this folder. Send the first message at the computer, then try again.";
const NOT_STOPPED: &str = "Antigravity did not stop the turn. Stop it at the computer.";
const NO_MODEL: &str = "Antigravity's model can't be changed from your phone. Change it at the computer with /model.";

/// Whether the person is answering an approval at the computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Local {
    No,
    /// They pressed a key in its dialog.
    Touched,
    /// They pressed Enter, a digit, Esc or Ctrl-C in it: the dialog closed.
    Decided,
}

#[derive(Debug)]
struct Asked {
    id: String,
    /// The waiting tool result's step.
    idx: i64,
    tool: String,
    local: Local,
    /// The phone answered it: the step's new status only removes it.
    answered: bool,
}

struct State {
    /// agy's conversation database, once the log knows it.
    database: Option<PathBuf>,
    /// agy wrote a prompt during this run: its session runs, past any question about the folder.
    live: bool,
    /// A turn runs, or a dialog waits in it.
    running: bool,
    /// Open approvals, oldest first: agy asks about them in this order.
    asked: Vec<Asked>,
}

impl State {
    /// The approval whose dialog is on the screen: the oldest one not answered yet.
    fn shown(&mut self) -> Option<&mut Asked> {
        self.asked
            .iter_mut()
            .find(|asked| !asked.answered && asked.local != Local::Decided)
    }
}

struct Input {
    writer: Box<dyn Write + Send>,
    keys: Keys,
}

struct Shared {
    /// agy's profile folder, which holds its conversations.
    profile: PathBuf,
    /// When the run began, in milliseconds since the epoch.
    began_ms: i64,
    state: Mutex<State>,
    input: Mutex<Option<Input>>,
    events: Mutex<Option<UnboundedSender<WbEvent>>>,
    /// agy's TUI has bracketed paste on.
    paste: AtomicBool,
    /// agy's terminal ended: the session takes no more commands.
    ended: AtomicBool,
    stopping: Duration,
}

/// The run's phone control. Clones share it.
#[derive(Clone)]
pub struct Control(Arc<Shared>);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Control {
    pub fn new(profile: PathBuf) -> Control {
        Control::stopping_within(profile, STOPPING)
    }

    fn stopping_within(profile: PathBuf, stopping: Duration) -> Control {
        Control(Arc::new(Shared {
            profile,
            began_ms: crate::session_log::now_ms(),
            state: Mutex::new(State {
                database: None,
                live: false,
                running: false,
                asked: Vec::new(),
            }),
            input: Mutex::new(None),
            events: Mutex::new(None),
            paste: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            stopping,
        }))
    }

    /// Where the run's live events go: the session log's thread.
    pub fn attach_events(&self, events: UnboundedSender<WbEvent>) {
        *lock(&self.0.events) = Some(events);
    }

    fn emit(&self, event: WbEvent) {
        if let Some(events) = lock(&self.0.events).as_ref() {
            let _ = events.send(event);
        }
    }

    /// Follows the conversation once the log knows it, reading it at each pass until `stop`.
    pub async fn run(self, mut conversation: watch::Receiver<Option<String>>, mut stop: watch::Receiver<bool>) {
        let id = tokio::select! {
            found = conversation.wait_for(Option::is_some) => match found {
                Ok(id) => id.clone().unwrap_or_default(),
                Err(_) => return,
            },
            _ = stop.wait_for(|stopped| *stopped) => return,
        };
        loop {
            let control = self.clone();
            let id = id.clone();
            let _ = tokio::task::spawn_blocking(move || {
                if lock(&control.0.state).database.is_none() {
                    let found = super::database(&control.0.profile, &id);
                    lock(&control.0.state).database = found;
                }
                control.pass();
            })
            .await;
            tokio::select! {
                _ = tokio::time::sleep(PASS) => {}
                _ = stop.wait_for(|stopped| *stopped) => return,
            }
        }
    }

    /// Reads the conversation: new waiting calls become approvals, and a call that no longer waits closes its own.
    pub fn pass(&self) {
        let Some(database) = lock(&self.0.state).database.clone() else {
            return;
        };
        let Ok(now) = live::read(&database) else {
            return;
        };
        let mut opened = Vec::new();
        let mut closed = Vec::new();
        {
            let mut state = lock(&self.0.state);
            state.running = now.running;
            if now.prompted_at_ms.is_some_and(|at| at >= self.0.began_ms) {
                state.live = true;
            }
            let (still, gone): (Vec<Asked>, Vec<Asked>) = std::mem::take(&mut state.asked)
                .into_iter()
                .partition(|asked| now.waiting.iter().any(|waiting| waiting.idx == asked.idx));
            state.asked = still;
            closed.extend(gone.into_iter().filter(|asked| !asked.answered));
            for waiting in now.waiting {
                if state.asked.iter().any(|asked| asked.idx == waiting.idx) {
                    continue;
                }
                let asked = Asked {
                    id: format!("agy-{}-{}", waiting.idx, waiting.call.id),
                    idx: waiting.idx,
                    tool: waiting.call.name.clone(),
                    local: Local::No,
                    answered: false,
                };
                opened.push((asked.id.clone(), waiting.call));
                state.asked.push(asked);
            }
        }
        for (id, call) in opened {
            let input = serde_json::from_str::<Value>(&call.input).unwrap_or(Value::String(call.input));
            self.emit(WbEvent::Approval {
                request_id: id,
                tool_use_id: Some(call.id),
                tool: call.name,
                description: input
                    .get("toolSummary")
                    .and_then(Value::as_str)
                    .filter(|text| !text.is_empty())
                    .map(String::from),
                input,
                suggestions: Vec::new(),
                parent: None,
                feature: None,
            });
        }
        for asked in closed {
            let decision = match antigravity_steps::read(&database, asked.idx, false)
                .ok()
                .and_then(|steps| steps.into_iter().next())
                .filter(|step| step.idx == asked.idx)
            {
                Some(step) if step.status == Status::Failed => Decision::Deny,
                Some(_) => Decision::Allow,
                None => Decision::Expired,
            };
            self.emit(WbEvent::ApprovalResolved {
                request_id: asked.id,
                decision,
                message: None,
            });
        }
    }

    /// Presses `key` in agy's terminal, then lets it settle.
    fn press(&self, key: &[u8]) -> Result<(), String> {
        let mut input = lock(&self.0.input);
        let input = input.as_mut().ok_or(ENDED)?;
        let ended = |_| ENDED.to_string();
        input.writer.write_all(key).map_err(ended)?;
        input.writer.flush().map_err(ended)?;
        // The person's keys wait meanwhile, so none lands right behind it.
        std::thread::sleep(SETTLE);
        Ok(())
    }

    /// The phone's answer to the approval on the screen, unless the person answered first or is answering now.
    fn approve(&self, request_id: &str, decision: Decision) -> Result<(), String> {
        let key = match decision {
            Decision::Expired => return Err("An expired answer is never sent.".into()),
            // agy keeps "always allow" rules of its own; the phone allows once.
            Decision::Allow | Decision::AllowSession => ALLOW,
            Decision::Deny => ESC,
        };
        let tool = {
            let mut state = lock(&self.0.state);
            if !state
                .asked
                .iter()
                .any(|asked| asked.id == request_id && !asked.answered)
            {
                return Err(WITHDRAWN.into());
            }
            let shown = state.shown().ok_or(ANSWERING)?;
            if shown.id != request_id {
                return Err(EARLIER.into());
            }
            if shown.local != Local::No {
                return Err(ANSWERING.into());
            }
            shown.answered = true;
            shown.tool.clone()
        };
        let decision = if decision == Decision::Deny {
            Decision::Deny
        } else {
            Decision::Allow
        };
        if let Err(why) = self.press(key) {
            if let Some(asked) = lock(&self.0.state)
                .asked
                .iter_mut()
                .find(|asked| asked.id == request_id)
            {
                asked.answered = false;
            }
            return Err(why);
        }
        self.emit(WbEvent::notice(notices::approval_notice(&tool, decision, false)));
        self.emit(WbEvent::ApprovalResolved {
            request_id: request_id.to_string(),
            decision,
            message: None,
        });
        Ok(())
    }

    /// Types the phone's message into agy's prompt box and sends it. agy queues a message sent during a turn.
    fn send(&self, text: &str) -> Result<(), String> {
        let text = clean(text);
        if text.trim().is_empty() {
            return Err("The message is empty.".into());
        }
        let mut input = lock(&self.0.input);
        let input = input.as_mut().ok_or(ENDED)?;
        {
            let mut state = lock(&self.0.state);
            if !state.live {
                return Err(STARTING.into());
            }
            if state.shown().is_some() {
                return Err("Antigravity is asking something at the computer. Answer it first.".into());
            }
        }
        if input.keys.draft {
            return Err("Someone is typing a message at the computer. Send yours once they have sent theirs.".into());
        }
        let paste = self.0.paste.load(Ordering::SeqCst);
        if !paste && text.contains('\n') {
            return Err("This terminal session takes one line at a time now.".into());
        }
        self.emit(WbEvent::notice(notices::SENT));
        let typed = if paste {
            format!("\x1b[200~{text}\x1b[201~")
        } else {
            text
        };
        let ended = |_| ENDED.to_string();
        input.writer.write_all(typed.as_bytes()).map_err(ended)?;
        input.writer.flush().map_err(ended)?;
        std::thread::sleep(SETTLE);
        input.writer.write_all(b"\r").map_err(ended)?;
        input.writer.flush().map_err(ended)
    }

    /// Stops the turn with Esc, and says so only once the conversation shows it ended. Nothing to stop is no error. A
    /// dialog the person has started answering is theirs: Stop then waits for them.
    fn stop(&self) -> Result<(), String> {
        if lock(&self.0.input).is_none() {
            return Ok(());
        }
        self.pass();
        let (running, touched) = {
            let mut state = lock(&self.0.state);
            let touched = state.shown().is_some_and(|shown| shown.local != Local::No);
            (state.running || state.shown().is_some(), touched)
        };
        if !running {
            return self.stopped();
        }
        if touched {
            return Err(ANSWERING.into());
        }
        self.press(ESC)?;
        let deadline = std::time::Instant::now() + self.0.stopping;
        let mut again = true;
        loop {
            std::thread::sleep(STOP_POLL);
            self.pass();
            if !lock(&self.0.state).running || self.0.ended.load(Ordering::SeqCst) {
                return self.stopped();
            }
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return Err(NOT_STOPPED.into());
            }
            // One more Esc halfway: a menu in agy's prompt box can take the first.
            if again && left < self.0.stopping / 2 {
                again = false;
                self.press(ESC)?;
            }
        }
    }

    fn stopped(&self) -> Result<(), String> {
        self.emit(WbEvent::notice(notices::STOPPED));
        Ok(())
    }

    /// Applies one phone command. It may wait a moment for the terminal, so the performer runs it off the runtime.
    fn apply(&self, action: Action) -> Result<(), String> {
        match action {
            Action::Send { text } => self.send(&text),
            Action::Stop => self.stop(),
            Action::Model { .. } => Err(NO_MODEL.into()),
            Action::ContinueAtReset { .. } => Err(notices::NO_LIMIT_STOP.into()),
            Action::Approve {
                request_id, decision, ..
            } => self.approve(&request_id, decision),
        }
    }
}

impl Relay for Control {
    fn terminal(&self, writer: Box<dyn Write + Send>) {
        *lock(&self.0.input) = Some(Input {
            writer,
            keys: Keys::default(),
        });
    }

    /// Nothing more is typed, and every open approval expires.
    fn closed(&self) {
        self.0.ended.store(true, Ordering::SeqCst);
        lock(&self.0.input).take();
        let open = std::mem::take(&mut lock(&self.0.state).asked);
        for asked in open.into_iter().filter(|asked| !asked.answered) {
            self.emit(WbEvent::ApprovalResolved {
                request_id: asked.id,
                decision: Decision::Expired,
                message: None,
            });
        }
    }

    fn paste(&self, on: bool) {
        self.0.paste.store(on, Ordering::SeqCst);
    }

    /// A key in an open dialog marks its approval as answered at the computer.
    fn typed(&self, bytes: &[u8]) -> std::io::Result<()> {
        let mut input = lock(&self.0.input);
        let Some(input) = input.as_mut() else {
            return Ok(());
        };
        {
            let mut state = lock(&self.0.state);
            let dialog = state.shown().is_some();
            let pressed = input.keys.feed(bytes, dialog);
            if pressed.key
                && let Some(shown) = state.shown()
            {
                shown.local = if pressed.decisive {
                    Local::Decided
                } else {
                    Local::Touched
                };
            }
        }
        input.writer.write_all(bytes)?;
        input.writer.flush()
    }
}

impl Performer for Control {
    fn ready(&self) -> bool {
        lock(&self.0.input).is_some()
    }
    fn ended(&self) -> bool {
        self.0.ended.load(Ordering::SeqCst)
    }
    fn perform<'a>(&'a self, _: &'a str, _: Option<i64>, action: Action) -> Performed<'a> {
        let control = self.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || control.apply(action))
                .await
                .unwrap_or_else(|_| Err("The terminal session could not take that command.".into()))
        })
    }
}

/// The phone's text with no control characters but new lines and tabs, so it cannot press keys.
fn clean(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
        .collect()
}

#[cfg(test)]
#[path = "control_tests.rs"]
mod tests;
