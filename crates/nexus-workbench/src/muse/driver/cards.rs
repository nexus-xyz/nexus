use std::collections::{HashMap, hash_map::Entry};

use serde_json::{Map, Value, json};

use super::{Driver, Id, Out, Request, RpcError, WbEvent, notice, raw_input, send, string};
use crate::event::{PLAN_TOOL, PermissionSuggestion, QUESTION_TOOL};

mod questions;

const SESSION: &str = "acceptForSession";

#[derive(Default)]
pub(super) struct Cards(HashMap<String, Seen>);

// Retain the stage after an answer. Muse can send the same request again with a new RPC ID.
#[derive(Default)]
struct Seen {
    number: u64,
    settled: bool,
    open: Option<Card>,
}

pub(super) type Answer = Result<(Option<Value>, Option<Map<String, Value>>), Option<String>>;

pub(super) struct CardReply {
    key: String,
    number: u64,
    turn: String,
    child: bool,
    cancel: Option<Value>,
}

struct Card {
    request_id: String,
    reply: CardReply,
    params: Value,
}

#[derive(Clone, Copy)]
enum Kind {
    Approval,
    Question,
}

impl Kind {
    fn key(self, params: &Value) -> Option<String> {
        let (prefix, field) = match self {
            Self::Approval => ("approval", "approvalId"),
            Self::Question => ("question", "userInputId"),
        };
        Some(format!("{prefix}/{}", string(params, field)?))
    }
}

impl Seen {
    fn withdraw(&mut self) -> Option<Out> {
        self.open.take().map(|card| Out::Cancelled {
            request_id: card.request_id,
        })
    }
}

impl Cards {
    fn advance(&mut self, key: String, number: u64, out: &mut Vec<Out>) -> Option<&mut Option<Card>> {
        let stage = match self.0.entry(key) {
            Entry::Vacant(entry) => entry.insert(Seen {
                number,
                ..Seen::default()
            }),
            Entry::Occupied(entry) if !entry.get().settled && entry.get().number < number => {
                let stage = entry.into_mut();
                out.extend(stage.withdraw());
                stage.number = number;
                stage
            }
            Entry::Occupied(_) => return None,
        };
        Some(&mut stage.open)
    }

    pub(super) fn notified(&mut self, method: &str, params: &Value) -> Vec<Out> {
        let kind = match method {
            "approval/resolved" | "approval/updated" => Kind::Approval,
            "userInput/settled" => Kind::Question,
            _ => return vec![],
        };
        let Some(key) = kind.key(params) else { return vec![] };
        if method != "approval/updated" {
            let stage = self.0.entry(key).or_default();
            stage.settled = true;
            return stage.withdraw().into_iter().collect();
        }
        let change = &params["change"];
        let Some(number) =
            requirement(params, &change["requirementId"]).filter(|_| string(change, "kind") == Some("stageResolved"))
        else {
            return vec![];
        };
        let stage = self.0.entry(key).or_default();
        if !stage.settled && stage.number <= number {
            stage.number = number;
            return stage.withdraw().into_iter().collect();
        }
        vec![]
    }

    fn withdraw_where(&mut self, matches: impl Fn(&Card) -> bool) -> Vec<Out> {
        self.0
            .values_mut()
            .filter_map(|state| {
                state.open.as_ref().filter(|card| matches(card))?;
                state.withdraw()
            })
            .collect()
    }

    pub(super) fn end_turn(&mut self) -> Vec<Out> {
        self.withdraw_where(|card| !card.reply.child)
    }

    pub(super) fn close(&mut self) -> Vec<Out> {
        self.withdraw_where(|_| true)
    }
}

impl Driver {
    pub(super) fn server_request(&mut self, id: Id, method: &str, params: Value) -> Vec<Out> {
        let kind = match method {
            "approval/request" => Kind::Approval,
            "userInput/request" => Kind::Question,
            _ => return self.unsupported_request(id),
        };
        if self.session.is_none() || string(&params, "sessionId") != self.session.as_deref() {
            let reason = "Muse Code sent a request outside the open session.";
            return vec![
                send(json!({"jsonrpc": "2.0", "id": id,
                "error": {"code": -32602, "message": reason}})),
                notice(reason),
            ];
        }
        let mut out = vec![send(json!({"jsonrpc": "2.0", "id": id, "result": {}}))];
        let Some(turn) = string(&params, "turnId").map(str::to_owned) else {
            out.extend(self.close("Muse Code sent a request without its turn ID. Restart the session.".into()));
            return out;
        };
        let parent = string(&params["subagentOrigin"], "subagentId").map(str::to_owned);
        let number = match kind {
            Kind::Approval => requirement(&params, &params["currentRequirementId"]),
            Kind::Question => Some(0),
        };
        let (Some(key), Some(number)) = (kind.key(&params), number) else {
            out.extend(self.stop_for_card(&turn, parent.is_some(), "Muse Code sent an incomplete request."));
            return out;
        };
        let request_id = format!("{key}/{number}");
        let reply = CardReply {
            key: key.clone(),
            number,
            turn,
            child: parent.is_some(),
            cancel: None,
        };
        if !reply.child && self.turn.as_ref().is_none_or(|active| active.id != reply.turn) {
            let reason = "Muse Code requested input for a turn that is no longer running.";
            out.push(notice(reason));
            if matches!(kind, Kind::Question) {
                out.push(self.question_command(reply, &params, Err(reason)));
            }
            return out;
        }
        let Some(open) = self.cards.advance(key, number, &mut out) else {
            return out;
        };
        let view = match kind {
            Kind::Approval => approval_view(&params),
            Kind::Question => questions::card(&params["questions"]).map(|input| (QUESTION_TOOL, input, vec![])),
        };
        if let Some((tool, input, suggestions)) = view {
            out.push(Out::Event(WbEvent::Approval {
                request_id: request_id.clone(),
                tool_use_id: string(&params, "itemId").map(str::to_owned),
                tool: tool.into(),
                input,
                description: string(&params, "reviewerReason").map(str::to_owned),
                suggestions,
                parent,
                feature: None,
            }));
            *open = Some(Card {
                request_id,
                reply,
                params,
            });
        } else if matches!(kind, Kind::Approval) {
            out.extend(self.stop_for_card(
                &reply.turn,
                reply.child,
                "Nexus could not show this Muse Code approval.",
            ));
        } else {
            let reason = "Nexus could not show this Muse Code question.";
            out.push(notice(reason));
            out.push(self.question_command(reply, &params, Err(reason)));
        }
        out
    }

    fn unsupported_request(&mut self, id: Id) -> Vec<Out> {
        let reason = "Nexus cannot show this Muse Code request yet.";
        let error = json!({"code": -32601, "message": reason});
        let mut out = vec![
            send(json!({"jsonrpc": "2.0", "id": id, "error": error})),
            notice(reason),
        ];
        if let Some(id) = self.turn.as_ref().map(|turn| turn.id.clone()) {
            out.extend(self.interrupt_turn(&id, false));
        }
        out
    }

    pub(super) fn answer_card(&mut self, request_id: &str, answer: Answer) -> Vec<Out> {
        let Some((key, _)) = request_id.rsplit_once('/') else {
            return vec![];
        };
        let Some(seen) = self.cards.0.get_mut(key) else {
            return vec![];
        };
        let Some(Card { reply, params, .. }) = seen.open.take_if(|card| card.request_id == request_id) else {
            return vec![];
        };
        if key.starts_with("question/") {
            let answers = match answer {
                Ok((None, Some(answers))) => match questions::answers(&params["questions"], &answers) {
                    Ok(answers) => Ok(answers),
                    Err(reason) => return vec![notice(reason), self.question_command(reply, &params, Err(reason))],
                },
                Err(_) => Err("The question was not answered."),
                Ok(_) => {
                    let reason = "Nexus could not read the Muse Code question answer.";
                    return vec![notice(reason), self.question_command(reply, &params, Err(reason))];
                }
            };
            return vec![self.question_command(reply, &params, answers)];
        }
        let (wanted, feedback) = match answer {
            Ok((None, None)) => (Choice::Once, None),
            Ok((Some(value), None)) if value.as_str() == Some(SESSION) => (Choice::Session, None),
            Err(feedback) => (Choice::Refuse, feedback),
            _ => {
                return self.stop_for_card(
                    &reply.turn,
                    reply.child,
                    "Nexus could not send that Muse Code approval answer.",
                );
            }
        };
        let Some(choice) = choice(&params, wanted) else {
            return self.stop_for_card(
                &reply.turn,
                reply.child,
                "Muse Code did not offer that approval answer.",
            );
        };
        let mut args = json!({
            "sessionId": params["sessionId"], "approvalId": params["approvalId"],
            "requirementId": params["currentRequirementId"], "choiceId": choice["choiceId"],
        });
        let mut out = Vec::new();
        if let Some(reason) = feedback {
            if choice["acceptsFeedback"].as_bool() == Some(true) {
                args["feedback"] = json!(reason);
            } else {
                out.push(notice("Muse Code did not accept a reason for this refusal."));
            }
        }
        out.push(self.command(Request::Card(reply), "approval/decide", args));
        out
    }

    fn question_command(&mut self, mut reply: CardReply, params: &Value, answer: Result<Vec<Value>, &str>) -> Out {
        let mut args = json!({"sessionId": params["sessionId"], "userInputId": params["userInputId"]});
        let method = match answer {
            Ok(answers) => {
                reply.cancel = Some(args.clone());
                args["answers"] = json!(answers);
                "userInput/answer"
            }
            Err(reason) => {
                args["reason"] = json!(reason);
                "userInput/cancel"
            }
        };
        self.command(Request::Card(reply), method, args)
    }

    pub(super) fn card_result(&mut self, mut reply: CardReply, result: Result<Value, RpcError>) -> Vec<Out> {
        let Err(error) = result else { return vec![] };
        let kind = error.data.as_ref().and_then(|data| string(data, "kind"));
        if matches!(
            kind,
            Some(
                "approvalAlreadyResolved"
                    | "approvalNotFound"
                    | "approvalRequirementStale"
                    | "userInputAlreadySettled"
                    | "userInputNotFound"
            )
        ) || self
            .cards
            .0
            .get(&reply.key)
            .is_some_and(|seen| seen.settled || seen.number > reply.number)
            || (!reply.child && self.turn.as_ref().is_none_or(|active| active.id != reply.turn))
        {
            return vec![];
        }
        if kind == Some("userInputAnswerInvalid")
            && let Some(mut args) = reply.cancel.take()
        {
            let reason = "Muse Code rejected the answer. Nexus skipped the question.";
            args["reason"] = json!(reason);
            return vec![
                notice(reason),
                self.command(Request::Card(reply), "userInput/cancel", args),
            ];
        }
        self.stop_for_card(
            &reply.turn,
            reply.child,
            format!("Muse Code could not apply the answer. {}", error.message),
        )
    }

    fn stop_for_card(&mut self, turn: &str, child: bool, reason: impl Into<String>) -> Vec<Out> {
        let reason = reason.into();
        if child {
            return self.close(reason);
        }
        let mut out = vec![notice(reason)];
        out.extend(self.interrupt_turn(turn, true));
        out
    }
}

#[derive(Clone, Copy)]
enum Choice {
    Once,
    Session,
    Refuse,
}

fn choice(params: &Value, wanted: Choice) -> Option<&Value> {
    let find = |decision, scope| {
        params["availableChoices"].as_array()?.iter().find(|choice| {
            string(choice, "choiceId").is_some()
                && string(choice, "decision") == Some(decision)
                && string(choice, "scope") == Some(scope)
        })
    };
    match wanted {
        Choice::Once => find("approved", "once"),
        Choice::Session => find("approvedForSession", "session"),
        Choice::Refuse => find("denied", "once").or_else(|| find("abort", "once")),
    }
}

fn requirement(params: &Value, requirement: &Value) -> Option<u64> {
    if requirement["approvalId"] != params["approvalId"] {
        return None;
    }
    requirement["sourceIndex"].as_u64()
}

fn approval_view(params: &Value) -> Option<(&str, Value, Vec<PermissionSuggestion>)> {
    let tool = string(params, "toolName")?;
    if matches!(tool, QUESTION_TOOL | PLAN_TOOL) {
        return None;
    }
    let input = raw_input(params["rawArgs"].as_str()?);
    choice(params, Choice::Once)?;
    choice(params, Choice::Refuse)?;
    let suggestions = choice(params, Choice::Session)
        .map(|choice| PermissionSuggestion {
            kind: SESSION.into(),
            label: string(choice, "label").unwrap_or("Allow for this session").into(),
            raw: json!(SESSION),
        })
        .into_iter()
        .collect();
    Some((tool, input, suggestions))
}
