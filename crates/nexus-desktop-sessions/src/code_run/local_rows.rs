//! What the person changes about a session on this computer, over the core protocol: its title and name, its place in
//! the list, and how its agent works.
//!
//! The sidebar still reads the sessions from the store. A row of the protocol leaves out much of what the sidebar
//! shows, such as the worktree, the pull requests, the cost and the state of a crew.
//!
//! None from [`SessionLogs::change_session`] sends the change the older way, as in `local_commands.rs`.

use nexus_protocol::args::{ConfigureSessionArgs, DeleteSessionArgs, UpdateSessionArgs};
use nexus_protocol::hello::Feature;
use nexus_protocol::ops::{ConfigureSession, DeleteSession, UpdateSession};
use nexus_protocol::rows::SessionRow;
use nexus_protocol::wire::Time;
use nexus_protocol_client::Client;
use nexus_workbench::agent_switch::AgentSwitch;
use nexus_workbench::api::{UpdateArgs, WORKTREE_DELETE_CONFIRMATION_REQUIRED};
use serde::Deserialize;
use serde_json::Value;

use super::local_commands::{Did, Not, UNHEARD, change, did};
use super::session_logs::SessionLogs;

/// A change in the protocol's words.
enum Words {
    Update(UpdateSessionArgs),
    Configure(ConfigureSessionArgs),
}

/// None: the protocol has no one call for all of `args`.
fn words(args: &UpdateArgs) -> Option<Words> {
    let UpdateArgs {
        thread_id,
        title,
        model,
        permission_mode,
        effort,
        fast,
        archived,
        orchestration,
        pinned,
        continue_at_reset,
        snoozed_until,
        keep_listed,
        settled,
        name,
        account,
    } = args.clone();
    // `settled: false` also keeps the session in the list when its pull request merges.
    let settled = match (settled, keep_listed) {
        (None, None) => None,
        (Some(true), None) => Some(true),
        (None | Some(false), Some(true)) => Some(false),
        _ => return None,
    };
    let snoozed_until = match snoozed_until {
        Some(until) => Some(time(until)?),
        None => None,
    };
    let updates = title.is_some()
        || archived.is_some()
        || pinned.is_some()
        || settled.is_some()
        || snoozed_until.is_some()
        || continue_at_reset.is_some()
        || name.is_some();
    let configures = model.is_some()
        || effort.is_some()
        || permission_mode.is_some()
        || fast.is_some()
        || orchestration.is_some()
        || account.is_some();
    let idempotency_key = Client::new_key();
    match (updates, configures) {
        (true, false) => Some(Words::Update(UpdateSessionArgs {
            session: thread_id,
            title,
            archived,
            pinned,
            settled,
            snoozed_until,
            continue_at_reset,
            name,
            idempotency_key,
        })),
        (false, true) => Some(Words::Configure(ConfigureSessionArgs {
            session: thread_id,
            agent: None,
            model,
            effort,
            mode: permission_mode,
            fast,
            orchestration,
            account,
            idempotency_key,
            ..ConfigureSessionArgs::default()
        })),
        _ => None,
    }
}

fn time(at: i64) -> Option<Time> {
    let at = chrono::DateTime::from_timestamp_millis(at)?;
    Some(Time(at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)))
}

/// Whether the engine knows every word above. An older background service ignores those it does not know, and its rows
/// lack these facts.
fn is_whole(row: &SessionRow) -> bool {
    row.listing.is_some() && row.mode.is_some() && row.name.is_some()
}

impl SessionLogs {
    /// Makes the changes in `args`. None: the engine did not make all of them, and to make them again does no harm.
    pub(super) async fn change_session(&self, args: &UpdateArgs) -> Did {
        let words = words(args)?;
        let client = self.client()?;
        // An older engine drops these two, and says that it made the change.
        if (args.orchestration.is_some() || args.account.is_some()) && !knows_lifecycle(&client) {
            return None;
        }
        let answer = match words {
            Words::Update(args) => change::<UpdateSession>(&client, &args, || true).await,
            Words::Configure(args) => {
                // The engine waits a moment for the running agent to take it. Stop must not wait behind that.
                let _on_its_way = self.on_its_way(&args.session);
                change::<ConfigureSession>(&client, &args, || true).await
            }
        };
        match answer {
            Ok(answer) => is_whole(&answer.row).then_some(Ok(())),
            Err(Not::Done(_)) => None,
            Err(Not::Heard) => Some(Err(UNHEARD.into())),
        }
    }

    /// Another agent for the session (`wb_thread_switch_agent`), with who pays for it.
    pub(super) async fn switch_agent(&self, args: &Value) -> Did {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Switch {
            thread_id: String,
            #[serde(flatten)]
            to: AgentSwitch,
        }
        let Switch { thread_id, to } = Switch::deserialize(args).ok()?;
        let client = self.client()?;
        if !knows_lifecycle(&client) {
            return None;
        }
        let args = ConfigureSessionArgs {
            session: thread_id,
            agent: Some(to.agent.as_str().into()),
            model: Some(to.model.unwrap_or_default()),
            effort: Some(to.effort.map_or_else(String::new, |effort| effort.as_str().into())),
            fast: Some(to.fast),
            expected_agent: Some(to.expected_agent.as_str().into()),
            via: Some(to.via.as_str().into()),
            account: Some(to.account.unwrap_or_default()),
            idempotency_key: Client::new_key(),
            ..ConfigureSessionArgs::default()
        };
        // The engine stops the old agent first. Stop must not wait behind that.
        let _on_its_way = self.on_its_way(&args.session);
        did(change::<ConfigureSession>(&client, &args, || true).await)
    }

    /// Deletes a session: the answer of `wb_thread_delete`, when `name` is that call. It says what stayed on the disk.
    pub(super) async fn delete_call(&self, name: &str, args: &Value) -> Option<Result<Value, String>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Delete {
            thread_id: String,
            #[serde(default)]
            discard_uncommitted: bool,
            /// The person can be asked, so work that would be lost is a question and not a refusal.
            #[serde(default)]
            offer_discard_uncommitted: bool,
        }
        if name != "wb_thread_delete" {
            return None;
        }
        let args = Delete::deserialize(args).ok()?;
        let client = self.client()?;
        if !knows_lifecycle(&client) {
            return None;
        }
        let delete = DeleteSessionArgs {
            session: args.thread_id,
            discard_uncommitted: args.discard_uncommitted.then_some(true),
            idempotency_key: Client::new_key(),
        };
        match change::<DeleteSession>(&client, &delete, || true).await {
            Ok(answer) => Some(Ok(answer.left.into())),
            Err(Not::Done(Some(error))) if error.code == "confirmation_required" && args.offer_discard_uncommitted => {
                Some(Err(WORKTREE_DELETE_CONFIRMATION_REQUIRED.into()))
            }
            Err(Not::Done(_)) => None,
            Err(Not::Heard) => Some(Err(UNHEARD.into())),
        }
    }
}

/// Whether the engine reads the later arguments of a stop, a delete, a new agent and an edited message. An older one
/// drops them.
pub(super) fn knows_lifecycle(client: &Client) -> bool {
    let hello = client.hello();
    hello.is_some_and(|hello| hello.features.contains(&Feature::SessionLifecycle))
}

#[cfg(test)]
#[path = "local_rows_tests.rs"]
mod tests;
