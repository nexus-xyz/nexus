//! Settings › Schedules' local bots: every trigger of a bot that runs on this computer, whole, the organization's bots'
//! too. A schedule that moved to a local bot, and an agent's cron schedule, run as these triggers. Each row says its
//! cron line, its IANA zone, its next three runs (in that zone and on this computer's clock), on or off, and who added
//! it. Turn off and Delete act on the trigger itself, on Gateway, whichever app runs the sessions: the person can
//! always stop their own. An organization's bot that the person may not change says who to ask. A bot whose schedules
//! did not read is listed with why, and the rest stay. Turning a trigger on stays on its bot's page, or on the card an
//! agent asks for.
//!
//! The list and the writes go through the window's account, with the paths `nexus_client` names
//! ([`nexus_workbench::schedules::local_triggers`]). Plain functions here say what a row shows.

use chrono::{DateTime, Utc};
use nexus_desktop_models::bot_schedule::reading;
use nexus_desktop_models::bot_trigger_edit::Known;
use nexus_desktop_models::bot_trigger_rows::title;
use nexus_workbench::schedules::local_triggers::{BotFailure, LocalTrigger};

/// The row's first line: the bot's name.
pub(crate) fn heading(trigger: &LocalTrigger) -> String {
    format!("{} · local bot", trigger.bot_name)
}

/// When it runs, in words, with the cron line and its zone: "Weekdays at 09:00 · 0 9 * * 1-5 · America/Sao_Paulo".
pub(crate) fn when(trigger: &LocalTrigger) -> String {
    let words = title(&trigger.trigger, Known::default());
    match &trigger.cron {
        Some(cron) => format!("{words} · {} · {}", cron.line, cron.timezone),
        None => words,
    }
}

/// On or off: a paused bot runs none of its triggers.
pub(crate) fn state(trigger: &LocalTrigger) -> &'static str {
    match (trigger.enabled, trigger.bot_paused) {
        (false, _) if trigger.created_by.is_some() => "Off · waiting for you",
        (false, _) => "Off",
        (true, true) => "On · its bot is paused",
        (true, false) => "On",
    }
}

/// What the group says while no one is signed in: local bots are the account's.
pub(crate) const SIGNED_OUT: &str = "Sign in to see your bots' schedules.";

/// Who added it: an agent, the person, or the organization (its owners and admins change it).
fn added(trigger: &LocalTrigger) -> &'static str {
    match (trigger.company, trigger.created_by.is_some()) {
        (true, _) => "Managed by your organization",
        (false, true) => "Added by an agent",
        (false, false) => "Added by you",
    }
}

/// The row's faint line: when, on or off, and who added it.
pub(crate) fn detail(trigger: &LocalTrigger) -> String {
    format!("{} · {} · {}", when(trigger), state(trigger), added(trigger))
}

/// A bot whose schedules did not read: whose it is.
pub(crate) fn failed_detail(failed: &BotFailure) -> String {
    if failed.company {
        "Managed by your organization. Ask an owner or admin of the organization about its schedules.".into()
    } else {
        "Its schedules did not load. Open its bot to pause it, or try again.".into()
    }
}

/// Its next three runs in its zone, and on this computer's clock (`local`) when that is another zone. None for a
/// trigger with no cron line. A trigger that is off shows the runs it would make.
pub(crate) fn runs(trigger: &LocalTrigger, now: DateTime<Utc>, local: &str) -> Vec<String> {
    let Some(cron) = &trigger.cron else {
        return Vec::new();
    };
    let Ok(read) = nexus_desktop_models::bot_cron::Cron::parse(&cron.line) else {
        return vec![format!("Nexus can't read the line “{}”.", cron.line)];
    };
    let read = reading(&read, &cron.timezone, local, now);
    let prefix = if trigger.enabled { "" } else { "Would run · " };
    [read.next, read.here]
        .into_iter()
        .filter(|line| !line.is_empty())
        .map(|line| format!("{prefix}{line}"))
        .collect()
}

/// The buttons a row shows: Turn off while it is on, Delete always, and Open its bot where the window opens bots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Control {
    TurnOff,
    Delete,
    OpenBot,
}

pub(crate) fn controls(trigger: &LocalTrigger, opens_bots: bool) -> Vec<Control> {
    let mut controls = Vec::new();
    if trigger.enabled {
        controls.push(Control::TurnOff);
    }
    controls.push(Control::Delete);
    if opens_bots {
        controls.push(Control::OpenBot);
    }
    controls
}

#[cfg(test)]
#[path = "bot_triggers_tests.rs"]
mod tests;
