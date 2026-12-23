//! The app actions (docs/protocol, "App actions"): the workbench's catalog ([`nexus_workbench::app_actions`]), run as for
//! a client with Outside access. The person sees the same notice, which names the client and undoes the change.
//!
//! Only the app's own service has them, and only for a client on this computer: they work on the person's sessions,
//! projects and windows there. A server and a cloud machine have none of these, and Gateway relays no action.

use nexus_protocol::args::{
    ActionTier, AppAction, Empty, ListAppActionsAnswer, RunAppActionAnswer, RunAppActionArgs, UndoAppActionArgs,
};
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops::{self, Operation};
use nexus_workbench::app_actions::{self, Action, Tier, UNDO, acp_setup};
use nexus_workbench::linked::{OrchCode, OrchError};
use serde_json::{Map, Value, json};

use super::calls::{Answer, Client, args, failed, ok, read};
use crate::server::{Peer, Server};

/// The longest client name that a notice shows.
const NAME: usize = 64;

/// Whether `server` offers the actions to a client at `peer`.
pub(super) fn offered(server: &Server, peer: Peer) -> bool {
    server.local.is_some() && peer == Peer::Local
}

/// The name in a client's hello, as a notice shows it.
pub(super) fn named(hello: &Value) -> String {
    let name = hello.pointer("/hello/client/name").and_then(Value::as_str);
    let name = name
        .map(str::trim)
        .filter(|name| !name.is_empty() && name.chars().count() <= NAME && !name.chars().any(char::is_control));
    name.unwrap_or("Another app").to_owned()
}

/// The catalog here. `undoAppAction` stands for its undo, and the setup of custom agents needs the app's own review.
fn catalog() -> impl Iterator<Item = &'static Action> {
    let all = app_actions::find_outside(None).into_iter();
    all.filter(|action| action.id != UNDO && action.id != acp_setup::LIST_PROFILES)
}

fn shown(action: &Action) -> AppAction {
    let mut hints = Map::from_iter([("summary".to_owned(), json!(action.summary))]);
    if let Some(ui) = action.ui {
        hints.insert("group".into(), json!(ui.group));
        if let Some(shortcut) = ui.shortcut {
            hints.insert("shortcut".into(), json!(shortcut));
        }
    }
    AppAction {
        id: action.id.to_owned(),
        title: action.ui.map_or(action.summary, |ui| ui.title).to_owned(),
        args: (action.args)(),
        tier: match action.tier {
            Tier::Read => ActionTier::Read,
            Tier::Reversible => ActionTier::Reversible,
            Tier::Confirm => ActionTier::Confirm,
        },
        hints,
    }
}

/// A refusal of the catalog's. `param`: the argument that a wrong input is in.
fn refused(error: OrchError, param: &str) -> ErrorObject {
    let OrchError { code, message, .. } = error;
    match code {
        OrchCode::BadInput => ErrorObject::new("invalid_request", message).with_param(param),
        OrchCode::UnknownAction => ErrorObject::new("action_not_found", message).with_param("action"),
        OrchCode::NotOwned => ErrorObject::new("owner_only", message),
        OrchCode::UiUnavailable => ErrorObject::new("ui_unavailable", message),
        OrchCode::PolicyLocked => ErrorObject::new("policy_locked", message),
        _ => failed(message),
    }
}

impl Client {
    pub(super) fn offers_actions(&self, call: &str) -> Answer<()> {
        match offered(&self.server, self.peer) {
            true => Ok(()),
            false => Err(ErrorObject::new(
                "unknown_call",
                format!("This Nexus host does not offer {call} here."),
            )),
        }
    }

    pub(super) fn list_actions(&self, call: Call) -> Answer {
        self.offers_actions(&call.call)?;
        let Empty {} = args::<ops::ListAppActions>(call.args)?;
        ok::<ops::ListAppActions>(&ListAppActionsAnswer {
            actions: catalog().map(shown).collect(),
        })
    }

    /// Runs `action` off the async threads: it reads the store, or waits for a window.
    async fn act(&self, action: &'static str, args: Value, param: &'static str) -> Answer<Value> {
        let client = self.name.clone();
        read(self.workbench(), move |workbench| {
            let done = workbench.run_app_action_outside(&client, action, &args);
            done.map_err(|error| refused(error, param))
        })
        .await
    }

    pub(super) async fn run_action(&self, call: Call) -> Answer {
        let RunAppActionArgs { action: id, args, .. } = args::<ops::RunAppAction>(call.args)?;
        let Some(action) = catalog().find(|action| action.id == id) else {
            let message = format!("No action has the id {id}. listAppActions has them all.");
            return Err(ErrorObject::new("action_not_found", message).with_param("action"));
        };
        if action.tier == Tier::Confirm {
            // As Outside access: only Nexus itself can show the person what they agree to.
            let message = format!("{id} asks the person first. Do it in Nexus.");
            return Err(
                ErrorObject::new("confirmation_required", message).with_detail("summary", json!(action.summary))
            );
        }
        let mut done = self.act(action.id, Value::Object(args), "args").await?;
        ok::<ops::RunAppAction>(&RunAppActionAnswer {
            run: done["undo"].as_str().map(str::to_owned),
            result: done["result"].take(),
        })
    }

    pub(super) async fn undo_action(&self, call: Call) -> Answer {
        let UndoAppActionArgs { run, .. } = args::<ops::UndoAppAction>(call.args)?;
        self.act(UNDO, json!({ "token": run }), "run").await?;
        ok::<ops::UndoAppAction>(&Empty {})
    }
}
