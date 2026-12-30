//! Confirm-tier actions ask the person first. `do_app_action` answers `pending` with a request id, and the calling
//! session shows a card, like the session-start card (`session_choice.rs`): Approve runs the action, Decline refuses it
//! with the code `declined`. Either way the answer reaches the agent as a message, which wakes it if its turn ended.
//!
//! Requests live in memory only: a restart forgets them, so nothing the person never saw runs.
//!
//! The same card asks the person to turn on an agent's schedule (`request_schedule_enable`,
//! [`crate::schedules::approval`]): Turn on turns it on, Not now leaves it off.

use serde_json::{Value, json};
use tokio::time::Instant;

use super::{Action, Owned, Runs, acp_setup, args_object, run_store, store};
use crate::Workbench;
use crate::event::WbEvent;
use crate::linked::{OrchCode, OrchError};
use crate::schedules::approval::{self, Approved, ScheduleCard};

/// The most requests one session may have waiting.
pub const MAX_WAITING: usize = 3;

pub use nexus_session_types::app_actions::ActionRequest;

pub mod mcp;

/// Why an answer is refused: the request has one, or it closed.
pub(crate) const NOT_WAITING: &str = "That request is no longer waiting.";

/// What Approve does.
enum Ask {
    Action {
        action: &'static Action,
        operation: Operation,
    },
    /// Turns schedule `id` on, if it is still the one the card showed.
    ScheduleOn { id: String, approved: Approved },
}

struct Waiting {
    caller: String,
    scope: String,
    ask: Ask,
    request: ActionRequest,
    order: u64,
}

enum Operation {
    Store(Value),
    Revoke(acp_setup::Revocation),
}

/// The requests waiting for the person, oldest first.
#[derive(Default)]
pub(crate) struct Requests {
    waiting: Vec<Waiting>,
    additions: Vec<mcp::Pending>,
    mcp_results: Vec<mcp::desktop::Receipt>,
    next_order: u64,
    /// Schedules the person answered Not now for, and when ([`approval::NOT_NOW_MS`]).
    not_now: Vec<NotNow>,
}

/// The person chose Not now on schedule `id`'s card, at `at` (epoch milliseconds), for the schedule as it showed.
struct NotNow {
    scope: String,
    id: String,
    at: i64,
    approved: Approved,
}

/// What the card asks for `action` with `args`, found before anything waits: a target the caller may not touch, or
/// bad arguments, refuse the call at once.
fn card(workbench: &Workbench, caller: &str, action: &Action, args: &Value) -> Result<(String, String), OrchError> {
    let targets = Owned::new(workbench);
    let empty = serde_json::Map::new();
    let args = match args {
        Value::Object(args) => args,
        Value::Null => &empty,
        _ => return Err(OrchError::new(OrchCode::BadInput, "The arguments are one JSON object.")),
    };
    match action.id {
        "session.delete" => store::session_delete_card(&targets, caller, args),
        "schedule.delete_person" => super::schedules::delete_card(workbench, &targets, args),
        id => Ok((format!("Run {id}?"), action.summary.to_string())),
    }
}

impl Requests {
    fn next_order(&mut self) -> u64 {
        self.next_order += 1;
        self.next_order
    }

    fn active(&mut self, now: Instant) -> &[Waiting] {
        self.remove_expired(now);
        &self.waiting
    }

    fn full_for(&mut self, caller: &str, now: Instant) -> bool {
        let store = self.active(now).iter().filter(|w| w.caller == caller).count();
        let additions = self.additions.iter().filter(|p| p.caller() == caller).count();
        store + additions >= MAX_WAITING
    }

    /// Adds `request` (its id is made here) for `caller`, unless [`MAX_WAITING`] wait already.
    fn enqueue(
        &mut self,
        caller: &str,
        scope: String,
        ask: Ask,
        mut request: ActionRequest,
        now: Instant,
    ) -> Result<String, OrchError> {
        if self.full_for(caller, now) {
            return Err(OrchError::new(
                OrchCode::BadInput,
                format!("{MAX_WAITING} requests already wait for the person. Wait for their answers."),
            ));
        }
        let id = format!("r_{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
        request.id = id.clone();
        let order = self.next_order();
        self.waiting.push(Waiting {
            caller: caller.into(),
            scope,
            ask,
            order,
            request,
        });
        Ok(id)
    }
}

impl Workbench {
    fn app_requests(&self) -> std::sync::MutexGuard<'_, Requests> {
        self.inner.app_requests.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Session `caller` asks to run Confirm-tier `action`: a card asks the person, and the call answers `pending`.
    pub(crate) fn ask_app_action(
        &self,
        caller: &str,
        action: &'static Action,
        args: Value,
    ) -> Result<Value, OrchError> {
        let (question, detail) = card(self, caller, action, &args)?;
        self.queue_app_action(caller, action, (question, detail), Operation::Store(args))
    }

    pub(in crate::app_actions) fn ask_acp_profile_revoke(
        &self,
        caller: &str,
        revocation: acp_setup::Revocation,
    ) -> Result<Value, OrchError> {
        let action = super::action(acp_setup::REVOKE_PROFILE).expect("registered revocation action");
        self.queue_app_action(caller, action, revocation.card(), Operation::Revoke(revocation))
    }

    fn queue_app_action(
        &self,
        caller: &str,
        action: &'static Action,
        (question, detail): (String, String),
        operation: Operation,
    ) -> Result<Value, OrchError> {
        let scope = match &operation {
            Operation::Store(_) => self.config().scope,
            Operation::Revoke(revocation) => revocation.scope().to_owned(),
        };
        let request = ActionRequest {
            id: String::new(),
            action: action.id.into(),
            question,
            detail,
            schedule: None,
        };
        let ask = Ask::Action { action, operation };
        let id = self
            .app_requests()
            .enqueue(caller, scope, ask, request, Instant::now())?;
        self.emit_summary(caller);
        Ok(json!({
            "status": "pending",
            "request": id,
            "next": "The person answers on a card in this session. End your turn: the answer arrives as a message.",
        }))
    }

    /// Session `caller` asks the person to turn a schedule on: a card shows it whole ([`approval`]), and the answer
    /// is the card's request id. A second ask for the same schedule, unchanged, gets the card already waiting.
    pub(crate) fn ask_schedule_enable(
        &self,
        caller: &str,
        approved: Approved,
        card: ScheduleCard,
    ) -> Result<String, OrchError> {
        let scope = self.config().scope;
        let id = {
            let mut requests = self.app_requests();
            let same_schedule = |w: &Waiting| {
                w.caller == caller
                    && w.scope == scope
                    && matches!(&w.ask, Ask::ScheduleOn { id, .. } if *id == card.schedule_id)
            };
            let waiting = requests.waiting.iter().find(|w| same_schedule(w)).map(|w| {
                let unchanged = matches!(&w.ask, Ask::ScheduleOn { approved: shown, .. } if *shown == approved);
                (w.request.id.clone(), unchanged)
            });
            if let Some((id, true)) = waiting {
                return Ok(id);
            }
            // The schedule changed since its card appeared: the new card replaces it.
            requests.waiting.retain(|w| !same_schedule(w));
            let request = ActionRequest {
                id: String::new(),
                action: approval::ACTION.into(),
                question: format!("Turn on the schedule “{}”?", card.title),
                detail: "This session's agent asks to start this on its own at these times. It stays off unless you \
                         turn it on. You can pause or delete it at any time in Settings."
                    .into(),
                schedule: Some(Box::new(card.to_value()?)),
            };
            let ask = Ask::ScheduleOn {
                id: card.schedule_id,
                approved,
            };
            requests.enqueue(caller, scope, ask, request, Instant::now())?
        };
        self.emit_summary(caller);
        Ok(id)
    }

    /// Whether the person chose Not now on schedule `id`, as `approved` shows it, less than
    /// [`approval::NOT_NOW_MS`] ago. A change to the schedule ends it.
    pub(crate) fn chose_not_now(&self, id: &str, approved: &Approved) -> bool {
        let now = self.config().schedule_clock.now();
        let scope = self.config().scope;
        let mut requests = self.app_requests();
        requests.not_now.retain(|n| now - n.at < approval::NOT_NOW_MS);
        requests
            .not_now
            .iter()
            .any(|n| n.scope == scope && n.id == id && n.approved == *approved)
    }

    /// The requests session `thread_id` has waiting, oldest first: its summary's `actionRequests`.
    pub(crate) fn app_action_requests(&self, thread_id: &str) -> Vec<ActionRequest> {
        self.visible_app_actions(thread_id)
    }

    /// The person's answer to request `request` of session `thread_id`: approve runs the action, as the agent asked
    /// it, with the ownership check again; decline refuses it. The agent hears the outcome as a message. Blocking:
    /// the action may wait on the store or on git.
    pub fn answer_app_action(&self, thread_id: &str, request: &str, approve: bool) -> crate::Result<Value> {
        let waiting = {
            let mut requests = self.app_requests();
            let at = requests
                .waiting
                .iter()
                .position(|w| w.caller == thread_id && w.request.id == request && self.in_org(&w.scope))
                .ok_or(NOT_WAITING)?;
            requests.waiting.remove(at)
        };
        self.emit_summary(thread_id);
        let (action, operation) = match waiting.ask {
            Ask::Action { action, operation } => (action, operation),
            Ask::ScheduleOn { id, approved } => {
                if !approve {
                    let at = self.config().schedule_clock.now();
                    let mut requests = self.app_requests();
                    requests.not_now.retain(|n| !(n.scope == waiting.scope && n.id == id));
                    requests.not_now.push(NotNow {
                        scope: waiting.scope,
                        id: id.clone(),
                        at,
                        approved: approved.clone(),
                    });
                }
                return self.answer_schedule_enable(thread_id, request, &id, &approved, approve);
            }
        };
        if !approve {
            let refusal = OrchError::new(
                OrchCode::Declined,
                format!("The person declined {}. Don't ask again unless they say so.", action.id),
            );
            self.tell_agent(thread_id, request, &json!({"status": "refused", "error": refusal}));
            return Ok(json!({"status": "declined"}));
        }
        let outcome = match (operation, action.runs) {
            // A window action goes to the window that shows the session that asked.
            (Operation::Store(args), Runs::Window(run)) => args_object(&args)
                .and_then(|args| super::window::run_window(self, &Owned::new(self), thread_id, run, &args)),
            (Operation::Store(args), _) => run_store(self, &Owned::new(self), action, &args),
            (Operation::Revoke(revocation), _) => revocation.apply(self, thread_id),
        };
        match outcome {
            Ok(outcome) => {
                let title = self.record(thread_id).map(|r| r.summary.title).unwrap_or_default();
                // A window change keeps its undo, as one that needs no card does.
                let undo = (matches!(action.runs, Runs::Window(_)) && !outcome.undo.is_empty())
                    .then(|| self.keep_app_undo(thread_id, action.id, &outcome.result, outcome.undo));
                self.tell_app_action(thread_id, &title, action, &outcome.result, undo.clone(), None);
                let mut done = json!({"status": "done", "result": outcome.result});
                if let Some(token) = undo {
                    done["undo"] = json!(token);
                }
                self.tell_agent(thread_id, request, &done);
                Ok(done)
            }
            Err(error) => {
                self.tell_agent(thread_id, request, &json!({"status": "refused", "error": error}));
                Err(error.message)
            }
        }
    }

    /// The person's answer on a schedule's card: Turn on turns it on ([`Workbench::turn_on_from_card`]), Not now
    /// leaves it off and listed. The agent hears which as a message.
    fn answer_schedule_enable(
        &self,
        thread_id: &str,
        request: &str,
        id: &str,
        approved: &Approved,
        approve: bool,
    ) -> crate::Result<Value> {
        if !approve {
            let declined = json!({"schedule_id": id, "status": "declined",
                "message": approval::NOT_NOW});
            self.tell_agent(thread_id, request, &declined);
            return Ok(json!({"status": "declined"}));
        }
        let turned_on = match crate::schedules::local_triggers::parse_reference(id) {
            // A local bot's trigger is on Gateway. This runs on a blocking thread (`answer_app_action`).
            Some((bot_id, trigger_id)) => match tokio::runtime::Handle::try_current() {
                Ok(runtime) => runtime.block_on(approval::trigger::turn_on_trigger_from_card(
                    self, bot_id, trigger_id, approved,
                )),
                Err(_) => Err("Nexus could not reach Gateway from here, so the schedule stays off.".to_string()),
            },
            None => self
                .turn_on_from_card(thread_id, id, approved)
                .map(|view| view.schedule.next_run_at),
        };
        match turned_on {
            Ok(next_run_at) => {
                let enabled = json!({"schedule_id": id, "status": "enabled", "next_run_at": next_run_at});
                self.tell_agent(thread_id, request, &enabled);
                Ok(enabled)
            }
            Err(error) => {
                let refused = json!({"schedule_id": id, "status": "refused", "message": error});
                self.tell_agent(thread_id, request, &refused);
                Err(error)
            }
        }
    }

    /// The answer to request `request`, for session `thread_id`'s agent. An agent that is not running finds it in the
    /// transcript.
    pub(super) fn tell_agent(&self, thread_id: &str, request: &str, answer: &Value) {
        let text = format!("The answer to your app action request {request}: {answer}");
        // `steer_notice` needs Tokio; without it the notice stays in the transcript.
        if tokio::runtime::Handle::try_current().is_ok() && self.steer_notice(thread_id, &text).is_ok() {
            return;
        }
        if let Err(error) = self.append(thread_id, WbEvent::notice(text)) {
            eprintln!("nexus-workbench: {thread_id}: {error}");
        }
    }
}
