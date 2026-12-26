//! The sessions that come from another session: `startFromSession` and `finishSession`.

use nexus_protocol::error::ErrorObject;
use nexus_protocol::related::{FinishSessionArgs, RelatedStart, SessionFinish, StartFromSessionArgs};
use serde_json::{Value, json};

use crate::FakeServer;
use crate::calls::{Answer, Effect, parse};
use crate::engine::Session;

/// Where a session comes from.
#[derive(Debug, Clone)]
pub(crate) struct Origin {
    /// `fork`, `sideChat` or `child`.
    pub(crate) kind: &'static str,
}

fn refused(message: &str) -> ErrorObject {
    ErrorObject::new("invalid_request", message)
}

impl FakeServer {
    pub(crate) fn start_from(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let args: StartFromSessionArgs = parse(args)?;
        let source = self.session(&args.session)?;
        if source.origin.as_ref().is_some_and(|origin| origin.kind == "sideChat") {
            return Err(refused("Nothing starts from a side chat."));
        }
        let mut row = source.row.clone();
        let workspace = source.workspace.clone();
        let (kind, title, parent) = match &args.start {
            RelatedStart::Fork { agent, account, .. } => {
                if account.is_some() && agent.is_none() {
                    return Err(refused("Name the account's agent too.").with_param("account"));
                }
                if let Some(agent) = agent {
                    row.insert("agent".into(), agent.as_str().into());
                }
                ("fork", row["title"].clone(), Value::Null)
            }
            RelatedStart::SideChat => ("sideChat", "Side chat".into(), Value::Null),
            RelatedStart::Child { text } if text.trim().is_empty() => {
                return Err(refused("A subsession needs a task.").with_param("text"));
            }
            RelatedStart::Child { text } => ("child", text.as_str().into(), args.session.as_str().into()),
        };
        let (id, now) = (format!("cs_{}", self.session_counter), self.now());
        self.session_counter += 1;
        for (field, value) in [
            ("id", id.as_str().into()),
            ("title", title),
            ("parent", parent),
            ("state", "stopped".into()),
            ("archived", false.into()),
            ("createdAt", now.as_str().into()),
            ("updatedAt", now.as_str().into()),
        ] {
            row.insert(field.into(), value);
        }
        for field in ["lastTurn", "forkOf"] {
            row.remove(field);
        }
        if kind == "fork" {
            row.insert("forkOf".into(), args.session.as_str().into());
        }
        let mut session = Session::new(row, workspace);
        session.origin = Some(Origin { kind });
        let row = session.row();
        self.sessions.insert(id.clone(), session);
        if let RelatedStart::Child { text } = args.start {
            after.push(Effect::Store {
                session: id,
                event: json!({"kind": "user", "text": text}),
                turn: None,
            });
        }
        Ok(json!({"row": row}))
    }

    pub(crate) fn finish(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let args: FinishSessionArgs = parse(args)?;
        let session = self.session(&args.session)?;
        let used = !session.events.is_empty();
        let origin = session.origin.clone();
        let is = |kind: &str| origin.as_ref().is_some_and(|origin| origin.kind == kind);
        match args.how {
            SessionFinish::Close if is("sideChat") => {
                if !used {
                    after.push(Effect::Delete { session: args.session });
                }
                Ok(if used { json!({}) } else { json!({"deleted": true}) })
            }
            SessionFinish::Close => Err(refused("That session is not a side chat.")),
            SessionFinish::SendBack if is("fork") || is("sideChat") => {
                Err(refused("This session has no answer to bring back yet."))
            }
            SessionFinish::SendBack => Err(refused("This session is not a fork.")),
            SessionFinish::Merge if !is("child") && !is("sideChat") => {
                let merged = self.session_mut(&args.session)?.workspace.merge_back()?;
                if merged["kind"] == "merged" {
                    let text = format!(
                        "Merged {} into {} on this computer.",
                        merged["branch"].as_str().unwrap_or_default(),
                        merged["into"].as_str().unwrap_or_default()
                    );
                    after.push(Effect::Store {
                        session: args.session,
                        event: json!({"kind": "notice", "text": text}),
                        turn: None,
                    });
                }
                Ok(json!({"merge": merged}))
            }
            SessionFinish::Merge | SessionFinish::Keep | SessionFinish::Discard if !is("child") => {
                Err(refused("This session is not a subsession."))
            }
            SessionFinish::Discard => {
                let session = self.session_mut(&args.session)?;
                session.row.insert("archived".into(), true.into());
                Ok(json!({"discarded": [args.session]}))
            }
            // The fake's subsessions make no commits.
            SessionFinish::Merge | SessionFinish::Keep => {
                let branch = format!("nexus/{}", args.session);
                Ok(json!({"merge": {"kind": "upToDate", "branch": branch, "into": "main"}}))
            }
            SessionFinish::Other(how) => Err(refused(&format!("This server does not know {how}.")).with_param("how")),
        }
    }
}
