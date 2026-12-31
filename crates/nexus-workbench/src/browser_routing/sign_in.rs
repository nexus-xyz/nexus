//! A command on a cloud machine opens a web page, such as a CLI's sign-in, in the session's browser in the person's
//! Nexus app. The machine's `BROWSER`, `xdg-open` and `www-browser` are nexus-host's shim, which asks the host to open
//! the link ([`Link`]). The host finds the command that asked ([`Caller`]), and Nexus's gate decides ([`Workbench::
//! sign_in_gate`]):
//!
//! - A command the person wrote, or their own shell, opens the page: the person asked for it.
//! - A command an agent wrote, or one that only names its session, asks the person every time, in every mode but Plan,
//!   which refuses it. Signing in is the person's alone ([`Level::PersonOnly`]), so Full access asks too, and the yes is
//!   never kept, like a purchase's.
//! - No session that the host knows: nothing opens, and the shim prints the link.
//!
//! The work goes to an app that offers the `signIn` feature, as `uiRequest`s of the session ([`OPEN`], [`CALLBACK`],
//! [`RESULT`]). The tab is the person's: the agent's browser tools neither read nor drive it. When the link names a
//! loopback `redirect_uri` ([`Callback`]), the app catches the tab's request to it, and the host sends that one request
//! to the port on the machine, then tells the app how it went.

pub mod caller;
pub mod link;

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;

pub use caller::{Caller, Leads};
pub use link::{Callback, Link};

use crate::Workbench;
use crate::tool_policy::ask::{Answered, Asking, Card, ask_person};
use crate::tool_policy::{Gate, Level, Server, gate};

/// The command that opens the person's tab: [`Open`] in, `{}` out once the tab shows.
pub const OPEN: &str = "open";
/// The command that waits for the tab's request to the [`Callback`]: `{ "id" }` in, [`Caught`] out. The app fails it
/// when the tab closes first.
pub const CALLBACK: &str = "callback";
/// The command that tells the tab how the callback went: [`Finished`] in, `{}` out.
pub const RESULT: &str = "result";
/// How long the app may take to show the tab.
pub const OPEN_WAIT: Duration = Duration::from_secs(60);
/// How long a sign-in may take in the tab, from its opening to its callback.
pub const CALLBACK_WAIT: Duration = Duration::from_secs(10 * 60);
/// The name of the approval card's tool. No agent can call it: the card is about the agent's command.
pub const CARD_TOOL: &str = "browser_sign_in";

/// [`OPEN`]'s arguments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Open {
    /// Names this sign-in in the later commands.
    pub id: String,
    pub url: String,
    /// The site, as the person reads it.
    pub site: String,
    pub callback: Option<Callback>,
}

/// [`CALLBACK`]'s answer: the tab's request to the callback, as the browser made it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Caught {
    /// `GET` or `POST`.
    pub method: String,
    /// The whole address, with its query.
    pub url: String,
    /// A `POST`'s form, as text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
}

/// [`RESULT`]'s arguments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Finished {
    pub id: String,
    /// The HTTP status the command's server answered. None: it did not answer.
    pub status: Option<u16>,
    /// Where the command's server sent the browser next, when that leaves the machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    /// Why the callback did not reach the command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Workbench {
    /// What leads the Linux session `leader`: a command of a session's shared terminal that runs now. The person's
    /// shells are the host's, which adds them.
    pub fn sign_in_leads(&self, leader: u32) -> Option<Leads> {
        self.inner.terminals.led_by(leader)
    }

    /// Nexus's gate for `caller`'s request to open `link`: Ok with the session to open it in, else why it does not open.
    /// `program` names the command on the person's card. An ask waits for the person, at most
    /// [`crate::tool_policy::ask::ASK_WAIT`].
    pub async fn sign_in_gate(&self, caller: &Caller, link: &Link, program: Option<&str>) -> Result<String, String> {
        let thread = match caller {
            Caller::Person { thread } => return Ok(thread.clone()),
            Caller::Agent { thread } => thread,
            Caller::Unknown => return Err("Nexus could not tell which session ran this command.".into()),
        };
        let record = self
            .record(thread)
            .map_err(|_| format!("This machine has no session {thread}."))?;
        let mode = self.effective_mode(&record).map_err(|error| error.message)?;
        match gate(mode, Level::PersonOnly) {
            Gate::Run => return Ok(thread.clone()),
            Gate::Refuse(why) => return Err(why),
            Gate::Ask => {}
        }
        let who = program.map_or_else(|| "A command".to_owned(), |program| format!("`{program}`"));
        let input = json!({"url": link.url, "site": link.site.as_str(), "program": program});
        let card = Card {
            server: Server::Browser,
            tool: CARD_TOOL,
            input: &input,
            description: format!(
                "{who}, which the agent ran, wants to open a page on {} in this session's browser, such as a sign-in. \
                 Allow opens it in a tab that only you use.",
                link.site
            ),
            suggestions: Vec::new(),
            asking: Asking::SignIn,
        };
        match ask_person(self, thread, card).await.map_err(|error| error.message)? {
            Answered::Allowed => Ok(thread.clone()),
            Answered::Denied => Err("The person did not open the page.".into()),
            Answered::Ended => Err("The agent's run ended before the person answered.".into()),
            Answered::Late => Err("The person did not answer in time.".into()),
        }
    }
}
