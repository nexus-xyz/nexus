//! Settings › Schedules' local bots: every trigger of a bot that runs on this computer, whole. A schedule that moved
//! to a local bot, and an agent's cron schedule, run as these triggers. Each row says its cron line, its IANA zone,
//! its next three runs (in that zone and on this computer's clock), on or off, and who added it. Turn off and Delete
//! act on the trigger itself, on Gateway, whichever app runs the sessions: the person can always stop one. Turning a
//! trigger on stays on its bot's page, or on the card an agent asks for.
//!
//! The list and the writes go through the window's account, with the paths `nexus_client` names
//! ([`nexus_workbench::schedules::local_triggers`]). Plain functions here say what a row shows.

use chrono::{DateTime, Utc};
use nexus_desktop_models::bot_schedule::reading;
use nexus_desktop_models::bot_trigger_edit::Known;
use nexus_desktop_models::bot_trigger_rows::title;
use nexus_workbench::schedules::local_triggers::LocalTrigger;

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

/// The row's faint line: when, on or off, and who added it.
pub(crate) fn detail(trigger: &LocalTrigger) -> String {
    let added = if trigger.created_by.is_some() {
        "Added by an agent"
    } else {
        "Added by you"
    };
    format!("{} · {} · {added}", when(trigger), state(trigger))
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
