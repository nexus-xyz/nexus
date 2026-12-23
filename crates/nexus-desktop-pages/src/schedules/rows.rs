//! What Settings › Schedules says about each schedule, and how it groups them: plain rules, tested without a window.

use chrono::TimeZone;
use nexus_workbench::driver::label as agent_label;
use nexus_workbench::event::PermissionMode;
use nexus_workbench::schedules::{Schedule, ScheduleView, TurnedOnFrom};

/// The group of the schedules whose project is no longer open here.
pub(crate) const CLOSED: &str = "Closed projects";
/// The state of a schedule a newer Nexus wrote, which this build cannot read whole.
pub(crate) const NEWER: &str = "Made by a newer Nexus";

/// A time with its zone, as a row's next run shows it: "Mon, Nov 9, 09:00 (Europe/Lisbon)".
pub(crate) fn at_in<Tz: TimeZone>(ms: i64, tz: &Tz, zone: &str) -> String
where
    Tz::Offset: std::fmt::Display,
{
    tz.timestamp_millis_opt(ms).single().map_or_else(String::new, |time| {
        format!("{} ({zone})", time.format("%a, %b %-d, %H:%M"))
    })
}

/// The permission mode's name, as the mode picker says it.
pub(crate) fn mode_label(mode: PermissionMode) -> &'static str {
    nexus_desktop_agents::modes::MODES
        .iter()
        .find(|(each, _, _)| *each == mode)
        .map_or("Default", |(_, text, _)| text)
}

/// On or off, and what that means now. `next` writes the next run's time.
pub(crate) fn state(schedule: &Schedule, next: impl Fn(i64) -> String) -> String {
    if schedule.moved.is_some() {
        return "Off here · runs as a local bot".into();
    }
    if schedule.newer {
        let on = if schedule.enabled { "On" } else { "Off" };
        return format!("{NEWER} · {on}");
    }
    match (schedule.enabled, schedule.next_run_at) {
        (false, _) if schedule.waits_for_person() => "Off · waiting for you".into(),
        (false, _) => "Off".into(),
        (true, Some(at)) => format!("On · next {}", next(at)),
        (true, None) => "On · runs when started".into(),
    }
}

/// Who turned an on schedule on, and when: "You turned it on from its card, Thu, Oct 29, 01:00 (Europe/Lisbon)".
/// None while it is off, or when Nexus did not keep it. `at` writes the time.
pub(crate) fn turned_on(schedule: &Schedule, at: impl Fn(i64) -> String) -> Option<String> {
    let on = schedule.turned_on.as_ref().filter(|_| schedule.enabled)?;
    let from = match on.from {
        TurnedOnFrom::Settings => "in Settings",
        TurnedOnFrom::Card => "from its card",
    };
    Some(format!("You turned it on {from}, {}", at(on.at)))
}

/// The row's faint line: when, the agent and its mode, on or off and the next run, who added it and turned it on,
/// and the last run.
pub(crate) fn detail(schedule: &Schedule, next: impl Fn(i64) -> String) -> String {
    let added = if schedule.created_by.is_some() {
        "Added by an agent"
    } else {
        "Added by you"
    };
    let who = match turned_on(schedule, &next) {
        Some(on) => format!("{added} · {on}"),
        None => added.to_string(),
    };
    let last = schedule.runs.first().map_or_else(
        || "Never ran".to_string(),
        |run| format!("Last run: {}", super::describe_run(run)),
    );
    // Its times, agent and mode may be in a shape this build cannot read: say only what it knows.
    if schedule.newer {
        return format!("{} · {who} · {last}", state(schedule, next));
    }
    format!(
        "{} · {} · {} · {} · {who} · {last}",
        super::describe_when(&schedule.when),
        agent_label(schedule.agent),
        mode_label(schedule.permission_mode),
        state(schedule, next),
    )
}

/// A button on a schedule's row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Control {
    /// The bot's page, for a schedule that moved to a local bot: it runs there now.
    OpenBot,
    TurnOn,
    TurnOff,
    RunNow,
    Edit,
    /// Add a webhook, or turn it off.
    Webhook,
    NewToken,
    Delete,
}

/// The buttons a row shows, in order. The person can always turn off a schedule that is on, and delete any: also
/// while another app runs them (`owned` false). Turning on, Run now, editing and the webhook need this build to run
/// them. A schedule that moved to a local bot runs as that bot's trigger: it has only Open where it runs, where the
/// person turns the trigger off or deletes it. Deleting the row here would leave the bot running, unlisted. A schedule
/// a newer Nexus wrote has only Turn off and Delete: this build cannot run or edit it.
pub(crate) fn controls(schedule: &Schedule, owned: bool, opens_bots: bool) -> Vec<Control> {
    if schedule.moved.is_some() {
        return if opens_bots { vec![Control::OpenBot] } else { Vec::new() };
    }
    let owned = owned && !schedule.newer;
    let mut controls = Vec::new();
    if schedule.enabled {
        controls.push(Control::TurnOff);
    } else if owned {
        controls.push(Control::TurnOn);
    }
    if owned {
        controls.extend([Control::RunNow, Control::Edit, Control::Webhook]);
        if schedule.webhook {
            controls.push(Control::NewToken);
        }
    }
    controls.push(Control::Delete);
    controls
}

/// The schedules by project: open projects by name, then the closed ones' in one group. Each keeps the list's order.
pub(crate) fn by_project<'a>(
    list: &'a [ScheduleView],
    projects: &[(String, String)],
) -> Vec<(String, Vec<&'a ScheduleView>)> {
    let mut groups: Vec<(String, Vec<&'a ScheduleView>)> = Vec::new();
    for view in list {
        let name = projects
            .iter()
            .find(|(id, _)| *id == view.schedule.project_id)
            .map_or(CLOSED, |(_, name)| name.as_str());
        match groups.iter_mut().find(|(group, _)| group == name) {
            Some((_, views)) => views.push(view),
            None => groups.push((name.to_string(), vec![view])),
        }
    }
    groups.sort_by_key(|(name, _)| (name == CLOSED, name.to_lowercase()));
    groups
}

#[cfg(test)]
#[path = "rows_tests.rs"]
mod tests;
