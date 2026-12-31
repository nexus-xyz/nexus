//! The `engineSettings` operations: what the person set for the engine of their computer.

use nexus_protocol::args::Empty;
use nexus_protocol::engine_settings::{
    CleanupChange, EngineSettings, Hook, HookChange, HookEvent, HookSettings, SubsessionSettings, SubsessionStart,
    SubsessionsChange, UpdateEngineSettingsArgs, WorktreeCleanup, WorktreeFolder, WorktreeSettings, WorktreesChange,
};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::requests::StartPlace;
use serde_json::{Value, json};

use crate::FakeServer;
use crate::calls::{Answer, parse};
use crate::own_computer::FOLDER;

type Change = Result<(), ErrorObject>;

fn refused(param: &str, message: &str) -> ErrorObject {
    ErrorObject::new("invalid_request", message).with_param(param)
}

fn usual(name: &str) -> WorktreeFolder {
    WorktreeFolder {
        path: format!("/home/person/{name}"),
        chosen: false,
    }
}

/// The settings of a person who changed none.
fn defaults() -> EngineSettings {
    EngineSettings {
        subsessions: SubsessionSettings {
            on: true,
            first_start: SubsessionStart::Ask,
            runs_on: StartPlace::Agent,
            other_agents: true,
            other_projects: true,
            agents: ["claude", "codex", "nexus"]
                .map(|agent| (agent.to_owned(), true))
                .into(),
            command_wakes: None,
        },
        worktrees: WorktreeSettings {
            folder: usual("nexus-worktrees"),
            reviews: usual("nexus-reviews"),
            branch_prefix: "nexus/".into(),
            cleanup: WorktreeCleanup::default(),
        },
        hooks: HookSettings {
            hooks: Vec::new(),
            locked: false,
        },
        local_history: false,
        outside_access: false,
    }
}

/// `most` or less. 0 takes the limit away.
fn limit(value: Option<u32>, most: u32, param: &str, limit: &mut Option<u32>) -> Change {
    match value {
        Some(value) if value > most => return Err(refused(param, &format!("Pick at most {most}."))),
        Some(value) => *limit = (value > 0).then_some(value),
        None => {}
    }
    Ok(())
}

fn subsessions(change: SubsessionsChange, now: &mut SubsessionSettings) -> Change {
    now.on = change.on.unwrap_or(now.on);
    now.other_agents = change.other_agents.unwrap_or(now.other_agents);
    now.other_projects = change.other_projects.unwrap_or(now.other_projects);
    match change.first_start {
        Some(SubsessionStart::Other(_)) => return Err(refused("subsessions.firstStart", "Pick ask, new or here.")),
        Some(start) => now.first_start = start,
        None => {}
    }
    match change.runs_on {
        Some(StartPlace::Other(_)) => {
            return Err(refused("subsessions.runsOn", "Pick computer, cloud or agent."));
        }
        Some(place) => now.runs_on = place,
        None => {}
    }
    for (agent, on) in change.agents {
        let kept = now.agents.get_mut(&agent);
        *kept.ok_or_else(|| refused("subsessions.agents", &format!("There is no agent {agent}.")))? = on;
    }
    limit(
        change.command_wakes,
        1000,
        "subsessions.commandWakes",
        &mut now.command_wakes,
    )
}

fn folder(path: Option<String>, param: &str, name: &str, now: &mut WorktreeFolder) -> Change {
    let Some(path) = path else { return Ok(()) };
    let path = path.trim().to_owned();
    if !path.is_empty() && !path.starts_with('/') && path != FOLDER {
        return Err(refused(param, &format!("{path} is not a full path.")));
    }
    *now = match path.is_empty() {
        true => usual(name),
        false => WorktreeFolder { path, chosen: true },
    };
    Ok(())
}

fn worktrees(change: WorktreesChange, now: &mut WorktreeSettings) -> Change {
    folder(change.folder, "worktrees.folder", "nexus-worktrees", &mut now.folder)?;
    folder(change.reviews, "worktrees.reviews", "nexus-reviews", &mut now.reviews)?;
    if let Some(prefix) = change.branch_prefix {
        let prefix = prefix.trim().to_owned();
        if prefix.contains(' ') {
            return Err(refused("worktrees.branchPrefix", "A branch's name has no space."));
        }
        now.branch_prefix = prefix;
    }
    if let Some(CleanupChange {
        merged,
        archived,
        idle_days,
    }) = change.cleanup
    {
        now.cleanup.merged = merged.unwrap_or(now.cleanup.merged);
        now.cleanup.archived = archived.unwrap_or(now.cleanup.archived);
        limit(idle_days, 365, "worktrees.cleanup.idleDays", &mut now.cleanup.idle_days)?;
    }
    Ok(())
}

fn hook(event: HookEvent, command: &str, timeout_secs: Option<u32>) -> Result<Hook, ErrorObject> {
    if matches!(event, HookEvent::Other(_)) {
        return Err(refused("hooks.event", "There is no such event."));
    }
    let command = command.trim().to_owned();
    if command.is_empty() {
        return Err(refused("hooks.command", "A hook needs a command."));
    }
    let timeout_secs = timeout_secs.unwrap_or(60);
    if !(1..=600).contains(&timeout_secs) {
        return Err(refused("hooks.timeoutSecs", "Pick from 1 to 600 seconds."));
    }
    Ok(Hook {
        id: format!("{}: {command}", event.as_str()),
        event,
        command,
        timeout_secs,
    })
}

fn hooks(change: HookChange, now: &mut Vec<Hook>) -> Change {
    let place = |now: &[Hook], id: &str| {
        let place = now.iter().position(|hook| hook.id == id);
        place.ok_or_else(|| refused("hooks.hook", "There is no such hook."))
    };
    let (at, hook) = match change {
        HookChange::Remove { hook } => {
            now.remove(place(now, &hook)?);
            return Ok(());
        }
        HookChange::Add {
            event,
            command,
            timeout_secs,
        } => (None, hook(event, &command, timeout_secs)?),
        HookChange::Replace {
            hook: id,
            event,
            command,
            timeout_secs,
        } => (Some(place(now, &id)?), hook(event, &command, timeout_secs)?),
    };
    let same = now.iter().position(|other| other.id == hook.id);
    if same.is_some() && same != at {
        return Err(refused("hooks.command", "This event already runs this command."));
    }
    match at {
        Some(at) => now[at] = hook,
        None => now.push(hook),
    }
    Ok(())
}

impl FakeServer {
    pub(crate) fn engine_settings(&self, args: &Value) -> Answer {
        let Empty {} = parse(args)?;
        Ok(json!(self.settings.clone().unwrap_or_else(defaults)))
    }

    pub(crate) fn update_engine_settings(&mut self, args: &Value) -> Answer {
        let args: UpdateEngineSettingsArgs = parse(args)?;
        let mut now = self.settings.clone().unwrap_or_else(defaults);
        if let Some(change) = args.subsessions {
            subsessions(change, &mut now.subsessions)?;
        }
        if let Some(change) = args.worktrees {
            worktrees(change, &mut now.worktrees)?;
        }
        if let Some(change) = args.hooks {
            hooks(change, &mut now.hooks.hooks)?;
        }
        now.local_history = args.local_history.unwrap_or(now.local_history);
        now.outside_access = args.outside_access.unwrap_or(now.outside_access);
        let shown = json!(now);
        self.settings = Some(now);
        Ok(shown)
    }
}
