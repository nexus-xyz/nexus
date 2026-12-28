//! The `gitSetup` operations. The fake's git knows no name until the person gives one, and its model always writes the
//! same words.

use nexus_protocol::error::ErrorObject;
use nexus_protocol::git_setup::{DraftKind, DraftSessionTextArgs, GitIdentity, SetGitIdentityArgs};
use nexus_protocol::workspace::GetSessionGitArgs;
use serde_json::{Value, json};

use crate::FakeServer;
use crate::calls::{Answer, parse};

impl FakeServer {
    pub(crate) fn git_identity(&self, args: &Value) -> Answer {
        let args: GetSessionGitArgs = parse(args)?;
        self.session(&args.session)?;
        Ok(json!(self.git_identity))
    }

    pub(crate) fn set_git_identity(&mut self, args: &Value) -> Answer {
        let SetGitIdentityArgs { name, email, .. } = parse(args)?;
        let refused = |message: &str| Err(ErrorObject::new("invalid_request", message));
        if name.trim().is_empty() {
            return refused("Enter your name.");
        }
        if !email.contains('@') {
            return refused("Enter an email address, like you@example.com.");
        }
        self.git_identity = GitIdentity {
            name: Some(name.trim().to_owned()),
            email: Some(email.trim().to_owned()),
        };
        Ok(json!({}))
    }

    pub(crate) fn draft_text(&self, args: &Value) -> Answer {
        let args: DraftSessionTextArgs = parse(args)?;
        self.session(&args.session)?;
        Ok(match args.kind {
            DraftKind::Commit => json!({"title": "Update the files"}),
            DraftKind::PullRequest => json!({"title": "Update the files", "body": "What changed, and why."}),
            DraftKind::Other(kind) => {
                let error = ErrorObject::new("invalid_request", format!("There is no draft of {kind}."));
                return Err(error.with_param("kind"));
            }
        })
    }
}
