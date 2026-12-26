//! The `gitSetup` operations: a name for git, and words that a model writes from a session's changes.

use nexus_protocol::args::Empty;
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::git_setup::SetGitIdentityArgs;
use nexus_protocol::ops::{self, Operation};

use super::calls::{Answer, Client, args, ok, read};
use super::workspace::refused;

pub(super) const COMMANDS: &[&str] = &[ops::SetGitIdentity::INFO.name];
pub(super) const READS: &[&str] = &[ops::GetGitIdentity::INFO.name, ops::DraftSessionText::INFO.name];

impl Client {
    pub(super) async fn read_git_setup(&self, call: Call) -> Answer {
        if call.call == ops::GetGitIdentity::INFO.name {
            let args = args::<ops::GetGitIdentity>(call.args)?;
            self.held(&args.session).await?;
            let identity = self.workbench().git_identity(&args.session, args.repo.as_deref()).await;
            return ok::<ops::GetGitIdentity>(&identity.map_err(refused)?);
        }
        let args = args::<ops::DraftSessionText>(call.args)?;
        self.held(&args.session).await?;
        let host = self.server.local.as_ref().or(self.server.tools_host.as_ref());
        let client = host.and_then(|host| host.client()).ok_or_else(|| {
            let message = "Sign in to Nexus on that computer first: a model writes the text through your account.";
            ErrorObject::new("engine_signed_out", message)
        })?;
        let draft = self.workbench().draft_session_text(&client, args).await;
        ok::<ops::DraftSessionText>(&draft.map_err(refused)?)
    }

    pub(super) async fn set_git_identity(&self, call: Call) -> Answer {
        let SetGitIdentityArgs { name, email, .. } = args::<ops::SetGitIdentity>(call.args)?;
        read(self.workbench(), move |workbench| {
            // `fuzz_tests.rs` sends good values too. The settings of whoever runs the tests are not theirs to write.
            #[cfg(test)]
            assert!(workbench.git_settings().is_some(), "a test names its own git settings");
            let saved = workbench.set_git_identity(&name, &email);
            saved.map_err(|reason| ErrorObject::new("invalid_request", reason))
        })
        .await?;
        ok::<ops::SetGitIdentity>(&Empty {})
    }
}

#[cfg(test)]
#[path = "git_setup_tests.rs"]
mod tests;
