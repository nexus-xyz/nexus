use serde_json::{Value, json};

use super::{Driver, InputOrigin, Out, QueuedTurn, Request, RpcError, ack, command_id, notice, string, wire};
use crate::event::Image;

pub(super) struct Prompt {
    input: Vec<Value>,
    origin: Option<InputOrigin>,
}

pub(super) struct RunningTurn {
    pub(super) id: String,
    own: bool,
}

pub(super) enum Interrupt {
    Pending { for_card: bool },
    Accepted,
    Failed,
}

pub(super) struct Submitted {
    id: String,
    stopping: bool,
    reclaimed: bool,
}

pub(super) enum Steer {
    FollowUp(Prompt, QueuedTurn),
    Linked(Prompt, i64),
}

pub(super) struct SentSteer {
    input: Steer,
    acknowledged: bool,
    order: i64,
    reserved: bool,
}

impl Prompt {
    pub(super) fn new(text: &str, images: Vec<Image>, origin: Option<InputOrigin>) -> Self {
        let mut input: Vec<_> = images
            .into_iter()
            .map(|image| json!({"type": "image", "mediaType": image.media_type, "base64Data": image.data}))
            .collect();
        if !text.is_empty() {
            input.push(json!({"type": "text", "text": text}));
        }
        Self { input, origin }
    }
}

impl Driver {
    pub(super) fn next_turn(&mut self) -> Vec<Out> {
        let Some(session) = self.session.clone() else {
            return vec![];
        };
        if self
            .pending
            .values()
            .any(|request| matches!(request, Request::Mode { .. }))
        {
            return vec![];
        }
        if let Some((request, profile)) = self.modes.pop_front() {
            return vec![self.command(
                Request::Mode { request, profile },
                "session/setPermissionProfile",
                json!({"sessionId": session, "profileId": profile}),
            )];
        }
        if self.submitted.is_some() || self.turn.is_some() || self.steers.values().any(|steer| steer.reserved) {
            return vec![];
        }
        let Some(prompt) = self.queue.pop_front() else {
            return vec![];
        };
        let id = command_id();
        if let Some(origin) = prompt.origin {
            self.receipts.insert(id.clone(), origin);
        }
        self.submitted = Some(Submitted {
            id: id.clone(),
            stopping: false,
            reclaimed: false,
        });
        let mut params = json!({"sessionId": session, "input": prompt.input});
        if let Some(effort) = self.effort {
            params["reasoningEffort"] = json!(effort.as_str());
        }
        let params = wire::command_params(params, &id);
        vec![self.request(Request::Start(id), "turn/start", params)]
    }

    pub(super) fn started(&mut self, params: &Value) -> Vec<Out> {
        let Some(id) = string(params, "turnId") else {
            return vec![];
        };
        if self.turn.is_some() {
            return vec![];
        }
        let mut out = Vec::new();
        let own = if self.submitted.as_ref().is_some_and(|sent| sent.id == id) {
            if self.submitted.take().is_some_and(|sent| sent.stopping) {
                out.extend(self.interrupt_turn(id, false));
            }
            false
        } else if let Some(mut steer) = self.steers.remove(id) {
            out.extend(steer.admitted());
            let (prompt, queued) = match steer.input {
                Steer::FollowUp(prompt, kind @ QueuedTurn::DriverInput(_)) => (prompt, Some(kind)),
                Steer::FollowUp(prompt, QueuedTurn::Notice(_)) | Steer::Linked(prompt, _) => (prompt, None),
            };
            if let Some(origin) = prompt.origin {
                self.receipts.insert(id.into(), origin);
            }
            if let Some(queued) = queued {
                if !steer.reserved {
                    out.push(Out::TurnQueued(queued));
                }
                false
            } else {
                out.push(Out::OwnTurnStarted);
                true
            }
        } else {
            out.extend([Out::OwnTurnStarted, notice("Muse Code started a turn on its own.")]);
            true
        };
        if own && self.submitted.as_ref().is_some_and(|sent| sent.stopping) {
            out.extend(self.interrupt_turn(id, false));
        }
        self.turn = Some(RunningTurn { id: id.into(), own });
        out
    }

    pub(super) fn start_result(&mut self, id: &str, result: Result<Value, RpcError>) -> Result<Vec<Out>, String> {
        if self.submitted.as_ref().is_none_or(|sent| sent.id != id) {
            return Ok(vec![]);
        }
        match result {
            Ok(result)
                if string(&result, "turnId") == Some(id)
                    && string(&result, "status") == Some("accepted")
                    && matches!(string(&result, "disposition"), Some("started" | "queued")) =>
            {
                Ok(vec![])
            }
            Ok(_) => Err("Muse Code returned an unknown turn start result. Restart the session.".into()),
            Err(error) => {
                let interrupted = self.submitted.take().is_some_and(|sent| sent.stopping);
                self.receipts.remove(id);
                let mut out = vec![result_event(Some(error.message), interrupted, 0)];
                out.extend(self.next_turn());
                Ok(out)
            }
        }
    }

    pub(super) fn steer(&mut self, input: Steer) -> Vec<Out> {
        let (Some(session), Some(turn)) = (self.session.clone(), self.turn.as_ref()) else {
            return self.defer(input);
        };
        let command = command_id();
        let params = wire::command_params(
            json!({
                "sessionId": session, "expectedTurnId": turn.id, "input": input.prompt().input,
            }),
            &command,
        );
        self.steers.insert(
            command.clone(),
            SentSteer {
                input,
                acknowledged: false,
                order: self.next_id,
                reserved: false,
            },
        );
        vec![self.request(
            Request::Steer {
                turn: turn.id.clone(),
                command,
            },
            "turn/steer",
            params,
        )]
    }

    fn defer(&mut self, input: Steer) -> Vec<Out> {
        let (prompt, retry) = match input {
            Steer::FollowUp(prompt, retry) => (prompt, retry),
            Steer::Linked(_, seq) => return vec![Out::LinkedSteer { seq, taken: false }],
        };
        self.queue.push_back(prompt);
        let mut out = vec![Out::TurnQueued(retry)];
        out.extend(self.next_turn());
        out
    }

    pub(super) fn steer_result(&mut self, turn: &str, command: &str, result: Result<Value, RpcError>) -> Vec<Out> {
        if let Ok(result) = &result
            && string(result, "turnId") == Some(turn)
        {
            return self
                .steers
                .get_mut(command)
                .and_then(SentSteer::admitted)
                .into_iter()
                .collect();
        }
        let Some(steer) = self.steers.remove(command) else {
            return vec![];
        };
        let mut out = self.defer(steer.input);
        if result.is_ok() {
            out.insert(0, notice("Muse Code returned an unknown steer result."));
        }
        out
    }

    pub(super) fn record_input(&mut self, command: &str) -> Vec<Out> {
        let mut out = Vec::new();
        let origin = if let Some(mut steer) = self.steers.remove(command) {
            out.extend(steer.admitted());
            steer.input.prompt().origin.clone()
        } else {
            self.receipts.remove(command)
        };
        if let Some(origin) = origin {
            out.push(Out::InputConfirmed { origins: vec![origin] });
        }
        out
    }

    pub(super) fn interrupt(&mut self, request: String) -> Vec<Out> {
        let mut out = vec![ack(request, None)];
        if let Some(sent) = self.submitted.as_mut().filter(|sent| !sent.stopping) {
            sent.stopping = true;
            let id = sent.id.clone();
            let params = json!({"sessionId": self.session, "turnId": id});
            out.push(self.command(Request::Unqueue(id), "turn/unqueue", params));
        }
        if let Some(id) = self.turn.as_ref().map(|turn| turn.id.clone()) {
            out.extend(self.interrupt_turn(&id, false));
        } else if self.submitted.is_none() && self.queue.pop_front().is_some() {
            out.push(result_event(None, true, 0));
        }
        out
    }

    pub(super) fn interrupt_turn(&mut self, id: &str, for_card: bool) -> Vec<Out> {
        if let Some(interrupt) = self.interrupts.get_mut(id) {
            match interrupt {
                Interrupt::Pending { for_card: pending } => *pending |= for_card,
                Interrupt::Failed if for_card => return self.failed_card_interrupt(),
                Interrupt::Accepted | Interrupt::Failed => {}
            }
            return vec![];
        }
        self.interrupts.insert(id.into(), Interrupt::Pending { for_card });
        vec![self.command(
            Request::Interrupt(id.into()),
            "turn/interrupt",
            json!({"sessionId": self.session, "turnId": id}),
        )]
    }

    pub(super) fn interrupt_result(&mut self, id: &str, result: Result<Value, RpcError>) -> Vec<Out> {
        let Some(interrupt) = self.interrupts.get_mut(id) else {
            return vec![];
        };
        let for_card = matches!(interrupt, Interrupt::Pending { for_card: true });
        *interrupt = if result.is_ok() {
            Interrupt::Accepted
        } else {
            Interrupt::Failed
        };
        if let Err(error) = result
            && for_card
            && error.data.as_ref().and_then(|data| string(data, "reason")) != Some("invalid_target")
        {
            return self.failed_card_interrupt();
        }
        vec![]
    }

    pub(super) fn unqueue_failed(&mut self, id: &str) -> Vec<Out> {
        if self.submitted.as_ref().is_some_and(|sent| sent.id == id)
            || self.turn.as_ref().is_some_and(|turn| turn.id == id)
        {
            return self.interrupt_turn(id, false);
        }
        vec![]
    }

    fn failed_card_interrupt(&mut self) -> Vec<Out> {
        self.close("Muse Code could not stop the turn waiting for input. Restart the session.".into())
    }

    pub(super) fn unqueued(&mut self, id: &str) -> Vec<Out> {
        let Some(sent) = self.submitted.as_mut().filter(|sent| sent.id == id) else {
            return vec![];
        };
        sent.reclaimed = true;
        self.interrupts.remove(id);
        let mut out: Vec<_> = self.finish_reclaimed().into_iter().collect();
        out.extend(self.next_turn());
        out
    }

    fn finish_reclaimed(&mut self) -> Option<Out> {
        if self.turn.is_some() || !self.submitted.as_ref()?.reclaimed {
            return None;
        }
        self.receipts.remove(&self.submitted.take()?.id);
        Some(result_event(None, true, 0))
    }

    pub(super) fn end_turn(&mut self, error: Option<String>, interrupted: bool, duration_ms: u64) -> Vec<Out> {
        let Some(turn) = self.turn.take() else { return vec![] };
        self.receipts.remove(&turn.id);
        self.interrupts.remove(&turn.id);
        let mut out = self.items.clear();
        out.extend(self.cards.end_turn());
        // Muse folds multiple unconsumed steers into one turn named by the first command.
        // Reserve before releasing Workbench's ordinary queued messages.
        if self.submitted.is_none()
            && let Some(steer) = self
                .steers
                .values_mut()
                .filter(|steer| steer.acknowledged)
                .min_by_key(|steer| steer.order)
            && !steer.reserved
            && let Steer::FollowUp(_, queued @ QueuedTurn::DriverInput(_)) = &steer.input
        {
            steer.reserved = true;
            out.push(Out::TurnQueued(queued.clone()));
        }
        out.push(if turn.own {
            Out::OwnTurnResult {
                duration_ms,
                error,
                interrupted,
            }
        } else {
            result_event(error, interrupted, duration_ms)
        });
        out.extend(self.finish_reclaimed());
        out.extend(self.next_turn());
        out
    }
}

impl Steer {
    fn prompt(&self) -> &Prompt {
        match self {
            Steer::FollowUp(prompt, _) | Steer::Linked(prompt, _) => prompt,
        }
    }
}

impl SentSteer {
    fn admitted(&mut self) -> Option<Out> {
        if std::mem::replace(&mut self.acknowledged, true) {
            return None;
        }
        match &self.input {
            Steer::FollowUp(_, QueuedTurn::Notice(text)) => Some(Out::NoticeInjected { text: text.clone() }),
            Steer::FollowUp(_, QueuedTurn::DriverInput(_)) => None,
            Steer::Linked(_, seq) => Some(Out::LinkedSteer { seq: *seq, taken: true }),
        }
    }
}

pub(super) fn result_event(error: Option<String>, interrupted: bool, duration_ms: u64) -> Out {
    Out::Result {
        total_cost_usd: None,
        duration_ms,
        error,
        interrupted,
        context_window: None,
    }
}
