//! A cloud session's menu, "Keep this machine awake": Follow my settings, For 1 hour, For 4 hours, Until I archive the
//! session, then Put the machine to sleep. The holds are the machine host's own (`host_keep_awake_set`, through
//! `Machines::keep_awake`); the sleep is Gateway's, through the app's cloud machines. The menu shows what the host last
//! said, read when the menu opens on an awake machine.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use futures::channel::oneshot;
use gpui_kit::*;
use nexus_task::SpawnBoxed;
use serde_json::{Value, json};

use super::Workspace;
use super::overlay::OverlaySlot;
use crate::machines::NOT_HERE;

/// One of the section's holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Choice {
    /// No hold of the person's: the settings decide.
    Follow,
    Hours(u32),
    /// Held while the session is not archived, at most the person's "Each machine" limit.
    UntilArchived,
}

/// The section's rows: their key and their hold.
pub(super) const CHOICES: [(&str, Choice); 4] = [
    ("cloud-awake-follow", Choice::Follow),
    ("cloud-awake-1h", Choice::Hours(1)),
    ("cloud-awake-4h", Choice::Hours(4)),
    ("cloud-awake-archived", Choice::UntilArchived),
];

/// "Each machine" when the host does not say: Gateway's default.
const MACHINE_HOLD_MINUTES: u64 = 720;

/// What the machine's host last said, as the menu needs it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Known {
    /// The sessions held until they are archived. None: a host without session holds.
    pub session_holds: Option<Vec<String>>,
    /// The person holds the machine for a time.
    pub held: bool,
    /// The person's "Each machine" limit.
    pub machine_hold_minutes: u64,
}

/// `host_keep_awake`'s answer, as [`Known`].
pub(super) fn known(answer: &Value) -> Known {
    Known {
        session_holds: answer.get("sessionHolds").and_then(Value::as_array).map(|holds| {
            holds
                .iter()
                .filter_map(|hold| hold.get("session").and_then(Value::as_str).map(str::to_string))
                .collect()
        }),
        held: answer
            .get("hold")
            .is_some_and(|hold| hold.get("by").and_then(Value::as_str) == Some("person")),
        machine_hold_minutes: answer
            .pointer("/settings/machineHoldMinutes")
            .and_then(Value::as_u64)
            .unwrap_or(MACHINE_HOLD_MINUTES),
    }
}

/// Whether the row shows: Until I archive the session only on a host that keeps session holds.
pub(super) fn offered(choice: Choice, known: Option<&Known>) -> bool {
    choice != Choice::UntilArchived || known.is_some_and(|known| known.session_holds.is_some())
}

pub(super) fn label(choice: Choice) -> String {
    match choice {
        Choice::Follow => "Follow my settings".into(),
        Choice::Hours(1) => "For 1 hour".into(),
        Choice::Hours(hours) => format!("For {hours} hours"),
        Choice::UntilArchived => "Until I archive the session".into(),
    }
}

/// The row's note at its right: the session hold's bound.
pub(super) fn hint(choice: Choice, known: Option<&Known>) -> Option<String> {
    (choice == Choice::UntilArchived).then(|| {
        let minutes = known.map_or(MACHINE_HOLD_MINUTES, |known| known.machine_hold_minutes);
        format!("at most {} h", minutes.div_ceil(60))
    })
}

/// Whether the row has the check: Follow while nothing of the person's holds the machine, Until I archive while
/// `thread` has its session hold. A hold for a time ends by itself, so no row stays checked for it.
pub(super) fn checked(choice: Choice, thread: &str, known: Option<&Known>) -> bool {
    let Some(known) = known else {
        return false;
    };
    let session_held = known
        .session_holds
        .as_ref()
        .is_some_and(|holds| holds.iter().any(|held| held == thread));
    match choice {
        Choice::Follow => !session_held && !known.held,
        Choice::UntilArchived => session_held,
        Choice::Hours(_) => false,
    }
}

/// The `host_keep_awake_set` bodies that make `choice`, in order.
pub(super) fn changes(choice: Choice, thread: &str, known: Option<&Known>) -> Vec<Value> {
    match choice {
        Choice::Follow => {
            let mut changes = Vec::new();
            if known.is_some_and(|known| known.session_holds.is_some()) {
                changes.push(json!({ "session": thread, "release": true }));
            }
            changes.push(json!({ "release": true }));
            changes
        }
        Choice::Hours(hours) => vec![json!({ "holdMinutes": hours * 60 })],
        Choice::UntilArchived => vec![json!({ "session": thread, "until": "archived" })],
    }
}

/// Each machine's last [`Known`], by machine id.
static KNOWN: LazyLock<Mutex<HashMap<String, Known>>> = LazyLock::new(Default::default);

pub(super) fn known_for(machine: &str) -> Option<Known> {
    KNOWN.lock().ok()?.get(machine).cloned()
}

fn keep(machine: &str, answer: &Value) {
    if let Ok(mut known) = KNOWN.lock() {
        known.insert(machine.to_string(), self::known(answer));
    }
}

/// Reads what holds `machine` now, for its menu: a no-wake read, so a sleeping machine stays asleep.
pub(super) fn refresh(machine: String, cx: &mut Context<Workspace>) {
    let answered = crate::machines::get().keep_awake(&machine, None);
    cx.spawn(async move |this, cx| {
        if let Ok(Ok(answer)) = answered.await {
            keep(&machine, &answer);
            this.update(cx, |_, cx| cx.notify()).ok();
        }
    })
    .detach();
}

/// The person picked `choice` for session `thread` on `machine`.
pub(super) fn choose(
    workspace: &mut Workspace,
    machine: String,
    thread: String,
    choice: Choice,
    cx: &mut Context<Workspace>,
) {
    workspace.overlay.close_session_menu();
    let changes = changes(choice, &thread, known_for(&machine).as_ref());
    cx.spawn(async move |this, cx| {
        let mut result = Ok(Value::Null);
        for change in changes {
            result = crate::machines::get()
                .keep_awake(&machine, Some(change))
                .await
                .unwrap_or_else(|_| Err("The machine did not answer.".into()));
            if result.is_err() {
                break;
            }
        }
        this.update(cx, |this, cx| {
            match result {
                Ok(answer) => keep(&machine, &answer),
                Err(error) => this.composer.pass_note(error, cx),
            }
            cx.notify();
        })
        .ok();
    })
    .detach();
    cx.notify();
}

/// Put the machine to sleep: Gateway sleeps it now, through the app's cloud machines, which stop reaching it first.
pub(super) fn sleep(workspace: &mut Workspace, machine: String, cx: &mut Context<Workspace>) {
    workspace.overlay.close_session_menu();
    let Some(cloud) = crate::cloud::get() else {
        workspace.composer.pass_note(NOT_HERE.to_string(), cx);
        cx.notify();
        return;
    };
    let (answer, answered) = oneshot::channel();
    crate::code_run::runtime().spawn_boxed(async move {
        let _ = answer.send(cloud.sleep(&machine).await);
    });
    cx.spawn(async move |this, cx| {
        let slept = answered
            .await
            .unwrap_or_else(|_| Err("The machine did not answer.".into()));
        if let Err(error) = slept {
            this.update(cx, |this, cx| this.composer.pass_note(error, cx)).ok();
        }
    })
    .detach();
    cx.notify();
}

#[cfg(test)]
#[path = "cloud_awake_menu_tests.rs"]
mod tests;
