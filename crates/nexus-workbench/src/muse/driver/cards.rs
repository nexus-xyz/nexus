use std::collections::{HashMap, hash_map::Entry};

use serde_json::{Value, json};

use super::{Driver, Id, Out, Request, RpcError, Say, WbEvent, notice, raw_input, send, string};
use crate::event::{PLAN_TOOL, PermissionSuggestion, QUESTION_TOOL};

mod questions;

const SESSION: &str = "acceptForSession";

#[derive(Default)]
pub(super) struct Cards(HashMap<String, Seen>);

// Retain the stage after an answer. Muse can send the same request again with a new RPC ID.
enum Seen {
    Stage { number: u64, open: Option<Card> },
    Settled,
}

struct Card {
    request_id: String,
    turn: String,
    parent: Option<String>,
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
        match self {
            Self::Stage { open, .. } => open.take().map(|card| Out::Cancelled {
                request_id: card.request_id,
            }),
            Self::Settled => None,
        }
    }
}

impl Cards {
    fn advance(&mut self, key: String, number: u64, out: &mut Vec<Out>) -> Option<&mut Option<Card>> {
        let next = Seen::Stage { number, open: None };
        let stage = match self.0.entry(key) {
            Entry::Vacant(entry) => entry.insert(next),
            Entry::Occupied(entry) if matches!(entry.get(), Seen::Stage { number: old, .. } if *old < number) => {
                let stage = entry.into_mut();
                out.extend(stage.withdraw());
                *stage = next;
                stage
            }
            Entry::Occupied(_) => return None,
        };
        match stage {
            Seen::Stage { open, .. } => Some(open),
            Seen::Settled => None,
        }
    }

    pub(super) fn notified(&mut self, method: &str, params: &Value) -> Vec<Out> {
        let kind = match method {
            "approval/resolved" | "approval/updated" => Kind::Approval,
            "userInput/settled" => Kind::Question,
            _ => return vec![],
        };
        let Some(key) = kind.key(params) else { return vec![] };
        if method != "approval/updated" {
            return self
                .0
                .insert(key, Seen::Settled)
                .and_then(|mut old| old.withdraw())
                .into_iter()
                .collect();
        }
        let change = &params["change"];
        let Some(number) =
            requirement(params, &change["requirementId"]).filter(|_| string(change, "kind") == Some("stageResolved"))
        else {
            return vec![];
        };
        let seen = Seen::Stage { number, open: None };
        let stage = self.0.entry(key).or_insert(seen);
        if matches!(stage, Seen::Stage { number: current, .. } if *current <= number) {
            let out = stage.withdraw();
            *stage = Seen::Stage { number, open: None };
            return out.into_iter().collect();
        }
        vec![]
    }

    fn withdraw_where(&mut self, matches: impl Fn(&Card) -> bool) -> Vec<Out> {
        self.0
            .values_mut()
            .filter_map(|state| {
                if let Seen::Stage { open: Some(card), .. } = state
                    && matches(card)
                {
                    state.withdraw()
                } else {
                    None
                }
            })
            .collect()
    }

    pub(super) fn end_turn(&mut self, turn: &str) -> Vec<Out> {
        self.withdraw_where(|card| card.parent.is_none() && card.turn == turn)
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
        let mut out = vec![send(json!({"jsonrpc": "2.0", "id": id, "result": {}}))];
        if self.session.is_none() || string(&params, "sessionId") != self.session.as_deref() {
            return out;
        }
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
            out.extend(self.stop_for_card(turn, parent.is_some(), "Muse Code sent an incomplete request."));
            return out;
        };
        let request_id = format!("{key}/{number}");
        let Some(open) = self.cards.advance(key, number, &mut out) else {
            return out;
        };
        if parent.is_none() && self.turn.as_ref().is_none_or(|active| active.id != turn) {
            out.push(notice(
                "Muse Code requested input for a turn that is no longer running.",
            ));
            return out;
        }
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
                parent: parent.clone(),
            }));
            *open = Some(Card {
                request_id,
                turn,
                parent,
                params,
            });
        } else if matches!(kind, Kind::Approval) {
            out.extend(self.stop_for_card(turn, parent.is_some(), "Nexus could not show this Muse Code approval."));
        } else {
            let reason = "Nexus could not show this Muse Code question.";
            out.push(notice(reason));
            out.push(self.question_command(turn, &params, Err(reason)));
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
            out.extend(self.interrupt_turn(&id));
        }
        out
    }

    pub(super) fn answer_card(&mut self, say: Say) -> Vec<Out> {
        let (request_id, answer) = match say {
            Say::Allow {
                request_id,
                remember,
                answers,
                ..
            } => (request_id, Ok((remember, answers))),
            Say::Deny { request_id, message } => (request_id, Err(message)),
            _ => unreachable!(),
        };
        let Some((key, _)) = request_id.rsplit_once('/') else {
            return vec![];
        };
        let Some(Seen::Stage { open, .. }) = self.cards.0.get_mut(key) else {
            return vec![];
        };
        if open.as_ref().is_none_or(|card| card.request_id != request_id) {
            return vec![];
        }
        let Some(Card {
            turn, parent, params, ..
        }) = open.take()
        else {
            return vec![];
        };
        if key.starts_with("question/") {
            let answers = match answer {
                Ok((None, Some(answers))) => match questions::answers(&params["questions"], &answers) {
                    Ok(answers) => Ok(answers),
                    Err(reason) => return vec![notice(reason), self.question_command(turn, &params, Err(reason))],
                },
                Err(_) => Err("The person skipped the question."),
                Ok(_) => {
                    let reason = "Nexus could not read the Muse Code question answer.";
                    return vec![notice(reason), self.question_command(turn, &params, Err(reason))];
                }
            };
            return vec![self.question_command(turn, &params, answers)];
        }
        let (wanted, feedback) = match answer {
            Ok((None, None)) => (Choice::Once, None),
            Ok((Some(value), None)) if value.as_str() == Some(SESSION) => (Choice::Session, None),
            Err(feedback) => (Choice::Refuse, feedback),
            _ => {
                return self.stop_for_card(
                    turn,
                    parent.is_some(),
                    "Nexus could not send that Muse Code approval answer.",
                );
            }
        };
        let Some(choice) = choice(&params, wanted) else {
            return self.stop_for_card(turn, parent.is_some(), "Muse Code did not offer that approval answer.");
        };
        let mut args = json!({
            "sessionId": params["sessionId"], "approvalId": params["approvalId"],
            "requirementId": params["currentRequirementId"], "choiceId": choice["choiceId"],
        });
        if let Some(reason) = feedback
            && choice["acceptsFeedback"].as_bool() == Some(true)
        {
            args["feedback"] = json!(reason);
        }
        vec![self.command(
            Request::Card {
                turn,
                child: parent.is_some(),
            },
            "approval/decide",
            args,
        )]
    }

    fn question_command(&mut self, turn: String, params: &Value, answer: Result<Vec<Value>, &str>) -> Out {
        let mut args = json!({"sessionId": params["sessionId"], "userInputId": params["userInputId"]});
        let method = match answer {
            Ok(answers) => {
                args["answers"] = json!(answers);
                "userInput/answer"
            }
            Err(reason) => {
                args["reason"] = json!(reason);
                "userInput/cancel"
            }
        };
        self.command(Request::Card { turn, child: false }, method, args)
    }

    pub(super) fn card_result(&mut self, turn: String, child: bool, result: Result<Value, RpcError>) -> Vec<Out> {
        match result {
            Ok(_) => vec![],
            Err(error) if error.code == -32051 => vec![], // approvalAlreadyResolved
            Err(error) => self.stop_for_card(
                turn,
                child,
                format!("Muse Code could not apply the answer. {}", error.message),
            ),
        }
    }

    fn stop_for_card(&mut self, turn: String, child: bool, reason: impl Into<String>) -> Vec<Out> {
        let args = json!({"sessionId": self.session, "turnId": turn});
        vec![
            notice(reason),
            self.command(Request::CardInterrupt { turn, child }, "turn/interrupt", args),
        ]
    }

    pub(super) fn card_interrupt_failed(&mut self, turn: &str, child: bool) -> Vec<Out> {
        if child || self.turn.as_ref().is_some_and(|active| active.id == turn) {
            return self.close("Muse Code could not stop the turn waiting for input. Restart the session.".into());
        }
        vec![]
    }
}

#[derive(Clone, Copy)]
enum Choice {
    Once,
    Session,
    Refuse,
}

fn choice(params: &Value, wanted: Choice) -> Option<&Value> {
    params["availableChoices"].as_array()?.iter().find(|choice| {
        string(choice, "choiceId").is_some_and(|id| id != "allow_local_mcp_tool")
            && matches!(
                (wanted, string(choice, "decision"), string(choice, "scope")),
                (Choice::Once, Some("approved"), Some("once"))
                    | (Choice::Session, Some("approvedForSession"), Some("session"))
                    | (Choice::Refuse, Some("denied" | "abort"), Some("once"))
            )
    })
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
