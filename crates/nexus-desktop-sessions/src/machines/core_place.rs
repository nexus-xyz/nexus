//! Where the person puts a cloud session in the list, and its name, over the core protocol: a pin, settled or back, a
//! snooze, and whether it goes on by itself at a usage limit's reset. The server keeps them and tells the machine, so a
//! machine that sleeps does not wake for them.
//!
//! A new title goes to the machine, as before: the server does not tell the machine of one. An archive does too. A cloud
//! session that the person archives or deletes goes with its machine, over Gateway's list of machines.

use futures::FutureExt as _;
use futures::future::BoxFuture;
use nexus_protocol::args::UpdateSessionArgs;
use nexus_protocol::ops::UpdateSession;
use nexus_protocol::rows::SessionRow;
use nexus_protocol::wire::Time;
use nexus_protocol_client::Client;
use nexus_workbench::api::UpdateArgs;
use serde::Deserialize as _;
use serde_json::Value;

use super::Machines;
use super::core_calls::ask;

/// The change in the protocol's words. None: `args` change something else too.
fn words(args: &UpdateArgs, session: String) -> Option<UpdateSessionArgs> {
    let UpdateArgs {
        thread_id: _,
        title: None,
        archived: None,
        model: None,
        permission_mode: None,
        effort: None,
        fast: None,
        orchestration: None,
        account: None,
        pinned,
        continue_at_reset,
        snoozed_until,
        keep_listed,
        settled,
        name,
    } = args.clone()
    else {
        return None;
    };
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
    Some(UpdateSessionArgs {
        session,
        title: None,
        archived: None,
        pinned,
        settled,
        snoozed_until,
        continue_at_reset,
        name,
        idempotency_key: Client::new_key(),
    })
}

fn time(at: i64) -> Option<Time> {
    let at = chrono::DateTime::from_timestamp_millis(at)?;
    Some(Time(at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)))
}

/// Whether the server took every part of `args`. An older one ignores those it does not know, and its rows lack them.
fn took(args: &UpdateArgs, row: &SessionRow) -> bool {
    let listing =
        args.pinned.is_some() || args.settled.is_some() || args.keep_listed.is_some() || args.snoozed_until.is_some();
    (!listing || row.listing.is_some()) && (args.name.is_none() || row.name.is_some())
}

impl Machines {
    /// Makes the changes in `args`. None: the server has no one call for all of them.
    pub(super) fn place(&self, machine: &str, args: &Value) -> Option<BoxFuture<'static, bool>> {
        let given = UpdateArgs::deserialize(args).ok()?;
        let (client, session) = self.on_server(machine, &given.thread_id)?;
        let args = words(&given, session)?;
        let (machines, machine) = (self.me.clone(), machine.to_owned());
        let done = async move {
            // Whatever the server does not take goes to the machine. To make the change again does no harm.
            let Ok(Ok(answer)) = ask::<UpdateSession>(client, args).await else {
                return false;
            };
            let took = took(&given, &answer.row);
            if took && let Some(machines) = machines.upgrade() {
                machines.placed(&machine, &given);
            }
            took
        };
        Some(done.boxed())
    }

    /// Shows the change now. The machine says the same once the server told it, at its next start when it sleeps.
    fn placed(&self, machine: &str, args: &UpdateArgs) {
        self.with_server(machine, |server| {
            let Some(held) = server.threads.get_mut(&args.thread_id) else {
                return;
            };
            if let Some(pinned) = args.pinned {
                held.pinned = pinned;
            }
            if let Some(until) = args.snoozed_until {
                held.aside.snoozed_until = Some(until).filter(|until| *until > 0);
            }
            if args.settled == Some(true) {
                held.aside.settled_at = held.aside.settled_at.or_else(|| Some(nexus_workbench::now_ms()));
            } else if args.settled.or(args.keep_listed).is_some() {
                held.aside.settled_at = None;
                held.aside.keep_listed = true;
            }
            if let (Some(on), Some(stop)) = (args.continue_at_reset, &mut held.limited) {
                stop.scheduled = on;
            }
            if let Some(name) = &args.name {
                held.name = Some(name.clone()).filter(|name| !name.is_empty());
            }
        });
        self.changed(machine);
    }
}

#[cfg(test)]
#[path = "core_place_tests.rs"]
mod tests;
