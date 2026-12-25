//! The `ownSessionWorktrees` operation. No other app runs on the fake's computer, and each session it has owns its folder.

use std::path::Path;

use nexus_protocol::error::ErrorObject;
use nexus_protocol::own_worktrees::{
    LeftToTheOther, OtherAppsPart, OwnSessionWorktreesAnswer, OwnSessionWorktreesArgs,
};
use serde_json::{Value, json};

use crate::FakeServer;
use crate::calls::{Answer, parse};

impl FakeServer {
    pub(crate) fn own_session_worktrees(&self, args: &Value) -> Answer {
        let args: OwnSessionWorktreesArgs = parse(args)?;
        if !Path::new(&args.other_data).has_root() {
            let error = ErrorObject::new("invalid_request", "There is no such folder on this computer.");
            return Err(error.with_param("otherData"));
        }
        let mut answer = OwnSessionWorktreesAnswer::default();
        for session in args.sessions.into_iter().map(|named| named.session) {
            match self.sessions.contains_key(&session) {
                true => answer.owned.push(session),
                false => answer.left.push(LeftToTheOther {
                    reason: format!("No session {session}."),
                    what: OtherAppsPart::Folder,
                    session,
                }),
            }
        }
        Ok(json!(answer))
    }
}
