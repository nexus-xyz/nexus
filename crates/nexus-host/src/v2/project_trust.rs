//! The `projectTrust` operations. A yes here lets a repository run commands on the person's computer, so only an app on
//! that computer has them: Gateway relays them for nobody, and no agent tool leads here.

use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops::{self, Operation};
use nexus_task::boxed;

use super::calls::{Answer, Client, args, ok};
use super::workspace::refused;
use crate::server::{Peer, Server};

pub(super) const COMMANDS: &[&str] = &[ops::AnswerProjectTrust::INFO.name];

/// Whether `server` offers the operations to a client at `peer`.
pub(super) fn offered(server: &Server, peer: Peer) -> bool {
    server.local.is_some() && peer == Peer::Local
}

impl Client {
    pub(super) async fn project_trust(&self, call: Call) -> Answer {
        if !offered(&self.server, self.peer) {
            let words = format!("This Nexus host does not offer {}.", call.call);
            return Err(ErrorObject::new("unknown_call", words));
        }
        if call.call == ops::GetProjectTrust::INFO.name {
            let args = args::<ops::GetProjectTrust>(call.args)?;
            self.held_if_named(args.session.as_ref()).await?;
            let trust = boxed(|| self.workbench().get_project_trust(args)).await;
            return ok::<ops::GetProjectTrust>(&trust.map_err(refused)?);
        }
        let args = args::<ops::AnswerProjectTrust>(call.args)?;
        self.held_if_named(args.session.as_ref()).await?;
        let trust = boxed(|| self.workbench().answer_project_trust(args)).await;
        ok::<ops::AnswerProjectTrust>(&trust.map_err(refused)?)
    }
}
