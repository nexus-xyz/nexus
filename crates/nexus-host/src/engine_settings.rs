//! What the person set for this computer's engine (docs/protocol, `engineSettings`), in the `settings.json` that the
//! person's apps share. A change goes to the file one setting at a time (`nexus_desktop_core::settings_file`), so
//! another app loses none of its own, and applies to the workbench at once.
#![expect(
    clippy::result_large_err,
    reason = "an error is what the client is told, built once for its call and sent at once"
)]

use std::path::PathBuf;
use std::sync::Mutex;

use nexus_desktop_core::hooks::{self, DEFAULT_TIMEOUT_SECS, Hook, HookEvent};
use nexus_desktop_core::policy::Policy;
use nexus_desktop_core::settings::{self, Settings, WorktreeRoot};
use nexus_desktop_core::settings_file::SettingsFile;
use nexus_protocol::engine_settings as wire;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::requests;
use nexus_workbench::event::SessionAgent;
use nexus_workbench::session_choice::{Preference, StartPlace};
use nexus_workbench::{WatchNoticeLimit, Workbench};

pub(crate) struct EngineSettings {
    file: SettingsFile,
    home: PathBuf,
    policy: fn() -> Policy,
    /// Held from a change until the workbench follows it, so the workbench ends on the last one.
    changing: Mutex<()>,
}

type Answer<T = ()> = Result<T, ErrorObject>;

fn refused(param: &str, reason: impl Into<String>) -> ErrorObject {
    ErrorObject::new("invalid_request", reason).with_param(param)
}

/// A fault that is not the call's: the same call can work later.
fn failed(reason: impl Into<String>) -> ErrorObject {
    ErrorObject::new("server_error", reason)
}

impl EngineSettings {
    pub fn new(file: SettingsFile, home: PathBuf) -> EngineSettings {
        EngineSettings {
            file,
            home,
            policy: || settings::managed().0,
            changing: Mutex::new(()),
        }
    }

    #[cfg(test)]
    pub fn with_policy(mut self, policy: fn() -> Policy) -> EngineSettings {
        self.policy = policy;
        self
    }

    /// Gives a new service the settings that its command line does not carry. The subsessions are in its config.
    pub fn start(&self, workbench: &Workbench, options: &crate::local::Options) {
        let settings = self.file.load();
        let (worktrees, reviews) = self.folders(&settings);
        workbench.set_worktree_roots(
            Some(options.worktrees.clone().unwrap_or(worktrees)),
            Some(options.reviews.clone().unwrap_or(reviews)),
        );
        // A prefix that git does not take, from a file edited by hand: the default stays.
        let _ = workbench.set_branch_prefix(&settings.branch_prefix_or_default());
        workbench.apply_account_choices(&settings.account_choices());
    }

    /// New sessions start on the plan accounts that `org` chose, and switch near a limit as the person set it.
    pub fn enter_org(&self, org: &str, workbench: &Workbench) {
        workbench.apply_account_choices(&self.file.load().account_choices_in(org));
    }

    pub fn read(&self) -> Answer<wire::EngineSettings> {
        // The defaults of a file that does not read are not what the person set.
        let settings = settings::read_for_update(&self.file.path).map_err(failed)?;
        Ok(self.shown(&settings))
    }

    /// Makes the whole of `change`, or refuses it and changes nothing.
    pub fn change(
        &self,
        change: wire::UpdateEngineSettingsArgs,
        workbench: &Workbench,
    ) -> Answer<wire::EngineSettings> {
        if change.hooks.is_some() && !(self.policy)().hooks_enabled {
            return Err(ErrorObject::new("policy_locked", hooks::OFF_BY_POLICY).with_param("hooks"));
        }
        let _changing = self.changing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let moves_folders = change.worktrees.is_some();
        let mut refusal = None;
        let changed = self.file.change(|settings| {
            apply(change, settings).map_err(|error| {
                let reason = error.message.clone();
                refusal = Some(error);
                reason
            })
        });
        // Only a refusal of the change itself is an answer to keep: the same call can work once the file is free.
        let (settings, ()) = changed.map_err(|reason| refusal.unwrap_or_else(|| failed(reason)))?;
        // New sessions follow the settings from now on. The workbench reads the hooks again at each event.
        workbench.set_subsessions(settings.subsessions());
        if moves_folders {
            let (worktrees, reviews) = self.folders(&settings);
            workbench.set_worktree_roots(Some(worktrees), Some(reviews));
            let _ = workbench.set_branch_prefix(&settings.branch_prefix_or_default());
        }
        Ok(self.shown(&settings))
    }

    fn folders(&self, settings: &Settings) -> (PathBuf, PathBuf) {
        settings.worktree_roots(&self.home)
    }

    fn shown(&self, settings: &Settings) -> wire::EngineSettings {
        let subsessions = settings.subsessions();
        let (worktrees, reviews) = self.folders(settings);
        let folder = |path: PathBuf, chosen: &Option<String>| wire::WorktreeFolder {
            path: path.to_string_lossy().into_owned(),
            chosen: chosen.as_ref().is_some_and(|chosen| !chosen.trim().is_empty()),
        };
        let cleanup = settings.worktree_cleanup.clone().unwrap_or_default();
        wire::EngineSettings {
            subsessions: wire::SubsessionSettings {
                on: subsessions.on,
                first_start: match subsessions.first_start {
                    Preference::Ask => wire::SubsessionStart::Ask,
                    Preference::New => wire::SubsessionStart::New,
                    Preference::Here => wire::SubsessionStart::Here,
                },
                runs_on: match subsessions.runs_on {
                    StartPlace::Local => requests::StartPlace::Computer,
                    StartPlace::Cloud => requests::StartPlace::Cloud,
                    StartPlace::Agent => requests::StartPlace::Agent,
                },
                other_agents: !subsessions.cross_agent_off,
                other_projects: subsessions.cross_project_on,
                agents: SessionAgent::ALL
                    .into_iter()
                    .map(|agent| (agent.as_str().to_owned(), subsessions.agents.allows(agent)))
                    .collect(),
                command_wakes: subsessions
                    .watch_notice_limit
                    .cap()
                    .and_then(|cap| u32::try_from(cap).ok()),
            },
            worktrees: wire::WorktreeSettings {
                folder: folder(worktrees, &settings.worktrees_dir),
                reviews: folder(reviews, &settings.reviews_dir),
                branch_prefix: settings.branch_prefix_or_default(),
                cleanup: wire::WorktreeCleanup {
                    merged: cleanup.merged,
                    archived: cleanup.archived,
                    idle_days: cleanup.idle_days.filter(|days| *days > 0),
                },
            },
            hooks: wire::HookSettings {
                hooks: settings.hooks.iter().map(shown_hook).collect(),
                locked: !(self.policy)().hooks_enabled,
            },
            local_history: nexus_desktop_core::session_history::enabled(settings),
            outside_access: settings.outside_access == Some(true),
        }
    }
}

fn shown_hook(hook: &Hook) -> wire::Hook {
    wire::Hook {
        id: hook.id(),
        event: hook.event.as_str().into(),
        command: hook.command.clone(),
        timeout_secs: u32::try_from(hook.timeout().as_secs()).unwrap_or(u32::MAX),
    }
}

fn apply(change: wire::UpdateEngineSettingsArgs, settings: &mut Settings) -> Answer {
    if let Some(change) = change.subsessions {
        subsessions(change, settings)?;
    }
    if let Some(change) = change.worktrees {
        worktrees(change, settings)?;
    }
    if let Some(change) = change.hooks {
        hook(change, settings)?;
    }
    if let Some(on) = change.local_history {
        settings.local_session_history = Some(on);
    }
    // The engine follows it within a second ([`crate::outside`]).
    if let Some(on) = change.outside_access {
        settings.outside_access = Some(on);
    }
    Ok(())
}

fn subsessions(change: wire::SubsessionsChange, settings: &mut Settings) -> Answer {
    if let Some(on) = change.on {
        settings.subsessions = Some(on);
    }
    if let Some(start) = change.first_start {
        let known = Preference::parse(start.as_str());
        let known = known.ok_or_else(|| refused("subsessions.firstStart", "Pick ask, new or here."))?;
        settings.subsessions_first_start = Some(known);
    }
    if let Some(place) = change.runs_on {
        settings.subsessions_runs_on = Some(match place {
            requests::StartPlace::Computer => StartPlace::Local,
            requests::StartPlace::Cloud => StartPlace::Cloud,
            requests::StartPlace::Agent => StartPlace::Agent,
            requests::StartPlace::Other(_) => {
                return Err(refused("subsessions.runsOn", "Pick computer, cloud or agent."));
            }
        });
    }
    if let Some(on) = change.other_agents {
        settings.set_cross_agent_subsessions(on);
    }
    if let Some(on) = change.other_projects {
        settings.set_cross_project_subsessions(on);
    }
    for (id, on) in change.agents {
        let agent = SessionAgent::ALL.into_iter().find(|agent| agent.as_str() == id);
        let agent = agent.ok_or_else(|| refused("subsessions.agents", format!("There is no agent {id}.")))?;
        settings.set_subsession_agent(agent, on);
    }
    if let Some(wakes) = change.command_wakes {
        let cap = (wakes > 0).then_some(wakes as usize);
        settings.watch_notice_limit = WatchNoticeLimit::try_from(cap).map_err(|_| {
            let reason = format!("Pick at most {}, or 0 for no limit.", WatchNoticeLimit::MAX);
            refused("subsessions.commandWakes", reason)
        })?;
    }
    Ok(())
}

fn worktrees(change: wire::WorktreesChange, settings: &mut Settings) -> Answer {
    for (param, root, path) in [
        ("worktrees.folder", WorktreeRoot::Worktrees, change.folder),
        ("worktrees.reviews", WorktreeRoot::Reviews, change.reviews),
    ] {
        if let Some(path) = path {
            let set = settings.set_worktree_root(root, Some(path.trim().to_owned()));
            set.map_err(|reason| refused(param, reason))?;
        }
    }
    if let Some(prefix) = change.branch_prefix {
        let set = settings.set_branch_prefix(Some(prefix));
        set.map_err(|reason| refused("worktrees.branchPrefix", reason))?;
    }
    if let Some(change) = change.cleanup {
        let mut rules = settings.worktree_cleanup.clone().unwrap_or_default();
        rules.merged = change.merged.unwrap_or(rules.merged);
        rules.archived = change.archived.unwrap_or(rules.archived);
        rules.idle_days = change.idle_days.or(rules.idle_days);
        let set = settings.set_cleanup_rules(rules);
        set.map_err(|reason| refused("worktrees.cleanup.idleDays", reason))?;
    }
    Ok(())
}

fn hook(change: wire::HookChange, settings: &mut Settings) -> Answer {
    let mut list = settings.hooks.clone();
    let place = |list: &[Hook], id: &str| {
        let place = list.iter().position(|hook| hook.id() == id);
        place.ok_or_else(|| refused("hooks.hook", "This hook is gone, or another app changed it."))
    };
    let (at, event, command, timeout_secs) = match change {
        wire::HookChange::Remove { hook } => {
            list.remove(place(&list, &hook)?);
            settings.hooks = list;
            return Ok(());
        }
        wire::HookChange::Add {
            event,
            command,
            timeout_secs,
        } => (None, event, command, timeout_secs),
        wire::HookChange::Replace {
            hook,
            event,
            command,
            timeout_secs,
        } => (Some(place(&list, &hook)?), event, command, timeout_secs),
    };
    let seconds = u64::from(timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS as u32));
    if !(1..=hooks::MAX_TIMEOUT_SECS).contains(&seconds) {
        let reason = format!("Pick from 1 to {} seconds.", hooks::MAX_TIMEOUT_SECS);
        return Err(refused("hooks.timeoutSecs", reason));
    }
    let hook = Hook {
        event: HookEvent::parse(event.as_str())
            .ok_or_else(|| refused("hooks.event", format!("There is no event {}.", event.as_str())))?,
        command,
        timeout_secs: Some(seconds),
    };
    let hook = hooks::checked(vec![hook]).map_err(|reason| refused("hooks.command", reason))?;
    let Some(hook) = hook.into_iter().next() else {
        return Ok(());
    };
    let same = list.iter().position(|other| other.id() == hook.id());
    if same.is_some() && same != at {
        return Err(refused("hooks.command", "This event already runs this command."));
    }
    match at {
        Some(at) => list[at] = hook,
        None => list.push(hook),
    }
    settings.hooks = list;
    Ok(())
}
