//! What the person allowed in each repository, by exact content ([`super::things`]), and what is new.
//!
//! A trusted repository's settings load, but one thing that runs by itself stays off until it is allowed. It is allowed
//! when one of these holds:
//!
//! - The person allowed exactly this content in this repository, on this computer.
//! - It was in the project's own folder when the person trusted the project. An answer from before Nexus kept this list
//!   takes in what the folder has when a session first starts there, for that folder only. A yes for another copy takes
//!   in nothing.
//! - It is on the repository's main branch, as the remote itself says it ([`super::main_branch`]).
//!
//! A folder can claim to be a copy. So while nothing shows that it is one ([`Workbench::confirmed_trust`]), a yes from
//! elsewhere counts there only for a thing whose id covers all that it runs ([`Thing::covered`]). The rest waits for the
//! person, or for the proof.
//!
//! A thing the person keeps off stays off, and does not ask again. What cannot be read has no id, so nothing allows it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

use super::claude_things::allow_rule;
use super::main_branch;
use super::repository::Repository;
use super::things::Thing;
use crate::event::{PermissionSuggestion, Project, SessionAgent};
use crate::store::Store;
use crate::{Result, Workbench};

/// The person's answers in one repository: each thing's id, and whether it may run.
pub(crate) type Answers = BTreeMap<String, bool>;

/// The agents whose project settings Nexus holds back.
pub(crate) const AGENTS: &[SessionAgent] = &[
    SessionAgent::Claude,
    #[cfg(feature = "opencode")]
    SessionAgent::Opencode,
    #[cfg(feature = "muse")]
    SessionAgent::Muse,
    #[cfg(feature = "vibe")]
    SessionAgent::Vibe,
];

/// Everything that `agent` would run by itself in `folder`, a folder of the project at `root`.
pub(crate) fn things_of(agent: SessionAgent, root: &Path, folder: &Path) -> Vec<Thing> {
    match agent {
        SessionAgent::Claude => super::claude_things::things(folder),
        #[cfg(feature = "opencode")]
        SessionAgent::Opencode => super::opencode_things::things(folder),
        #[cfg(feature = "muse")]
        SessionAgent::Muse => crate::muse::things(folder),
        #[cfg(feature = "vibe")]
        SessionAgent::Vibe => crate::harness::vibe::trust::things(root, folder),
        _ => {
            let _ = root;
            Vec::new()
        }
    }
}

/// Whether `agent` can leave out one thing, and not only the whole project.
pub(crate) fn leaves_out_one(agent: SessionAgent) -> bool {
    agent == SessionAgent::Claude
}

/// Where a yes to a project as it is counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Copies {
    /// In every copy of the repository: the person answered the question about it.
    All,
    /// In this folder: the person picked it, or answered before Nexus asked about single things.
    This,
}

/// Allows what the project's own folder has now, but for what the person keeps off: this yes does not name it.
pub(super) fn adopt(store: &Store, repository: &Repository, root: &Path, copies: Copies) -> Result<()> {
    let things: BTreeSet<String> = AGENTS
        .iter()
        .flat_map(|agent| things_of(*agent, root, root))
        .map(|thing| thing.id)
        .collect();
    let known = store.trust_answers(repository)?;
    let new = things.iter().filter(|id| !known.contains_key(*id)).map(String::as_str);
    match copies {
        Copies::All => store.answer_things(repository, new, true)?,
        Copies::This => store.allow_things_here(repository, new)?,
    }
    store.set_adopted(root)
}

/// The answers that count for `things` of the project's folder, which is `confirmed` as a copy of `repository` or not.
pub(crate) fn that_count(store: &Store, repository: &Repository, confirmed: bool, things: &[Thing]) -> Result<Answers> {
    let mut answers = store.trust_answers(repository)?;
    if !confirmed {
        let here = store.things_allowed_here(repository)?;
        let covered = |id: &String| things.iter().any(|thing| thing.id == *id && thing.covered);
        answers.retain(|id, allowed| !*allowed || here.contains(id) || covered(id));
    }
    Ok(answers)
}

/// The answers for a session of `agent` in `folder` of a trusted `project`. With `ask_remote`, a thing nobody answered
/// is looked for on the repository's main branch, which takes some seconds: not on the async threads.
pub(crate) fn answers(
    workbench: &Workbench,
    agent: SessionAgent,
    project: &Project,
    folder: &Path,
    ask_remote: bool,
) -> Result<Answers> {
    let root = Path::new(&project.path);
    let repository = Repository::of(root);
    let scope = workbench.config().scope;
    let things = things_of(agent, root, folder);
    let confirmed = workbench.confirmed_trust(&project.id)? == Some(true);
    let (known, proves) = {
        let store = workbench.store();
        // A yes from before this list, also when there is nothing to take in: what comes later is new.
        if !store.adopted(root)? && store.trusted_itself(&project.id, &repository)? {
            adopt(&store, &repository, root, Copies::This)?;
        }
        (
            that_count(&store, &repository, confirmed, &things)?,
            store.remote_trusted(&repository, &scope)?,
        )
    };
    // What the main branch runs says nothing about the other files of a folder that is not confirmed.
    let new = things.iter().filter(|thing| thing.is_new(&known));
    let new: Vec<&Thing> = new.filter(|thing| confirmed || thing.covered).collect();
    if new.is_empty() || !ask_remote || !proves {
        return Ok(known);
    }
    let tools = workbench.inner.host.tool_path();
    let Some(on_main) = main_branch::ids(agent, root, folder, &new, &tools) else {
        return Ok(known);
    };
    let new = new.iter().map(|thing| thing.id.as_str());
    let store = workbench.store();
    store.answer_things(&repository, new.filter(|id| on_main.contains(*id)), true)?;
    that_count(&store, &repository, confirmed, &things)
}

/// The rules of an "Always allow in this project" that a person is about to pick. Claude Code writes them into the
/// project's settings itself, where they would be new at the next start.
pub struct Picked {
    project: String,
    things: Vec<String>,
}

impl Picked {
    /// The rule of a `wb_approve` with `args`. None for any other answer.
    pub fn of(workbench: &Workbench, args: &Value) -> Option<Self> {
        let index = args["suggestion"]
            .as_u64()
            .filter(|_| args["decision"] == "allowSession")?;
        let index = usize::try_from(index).ok()?;
        Self::at(
            workbench,
            args["threadId"].as_str()?,
            args["requestId"].as_str()?,
            |_| Some(index),
        )
    }

    /// The rule that the core protocol's `allowAlways` picks for the prompt `request`.
    pub fn always(workbench: &Workbench, session: &str, request: &str) -> Option<Self> {
        Self::at(
            workbench,
            session,
            request,
            nexus_protocol::prompt_events::always_suggestion,
        )
    }

    fn at(
        workbench: &Workbench,
        session: &str,
        request: &str,
        pick: impl Fn(&[PermissionSuggestion]) -> Option<usize>,
    ) -> Option<Self> {
        let suggestions = workbench.approval_suggestions(session, request).ok()?;
        let rule = &suggestions.get(pick(&suggestions)?)?.raw;
        let folder = workbench.folder(session).ok()?;
        Some(Self {
            project: workbench.record(session).ok()?.summary.project_id,
            things: rules(rule).iter().map(|rule| allow_rule(&folder, rule).id).collect(),
        })
    }

    /// The answer went through. Only for one from an app on the person's own computer: no other may change what is kept.
    pub fn allow(&self, workbench: &Workbench) -> Result<()> {
        let store = workbench.store();
        let Some(project) = store.project(&self.project)? else {
            return Ok(());
        };
        let repository = Repository::of(Path::new(&project.path));
        store.answer_things(&repository, self.things.iter().map(String::as_str), true)
    }
}

/// The rules that `suggestion` adds to the project's settings, as Claude Code writes them there.
fn rules(suggestion: &Value) -> Vec<String> {
    let kept = ["localSettings", "projectSettings"].contains(&suggestion["destination"].as_str().unwrap_or_default());
    if !kept || suggestion["type"] != "addRules" || suggestion["behavior"] != "allow" {
        return Vec::new();
    }
    let rules = suggestion["rules"].as_array().into_iter().flatten();
    let text = |rule: &Value| -> Option<Vec<String>> {
        let tool = rule["toolName"].as_str()?;
        let Some(content) = rule["ruleContent"].as_str() else {
            return Some(vec![tool.to_string()]);
        };
        let escaped = content.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)");
        Some(vec![format!("{tool}({content})"), format!("{tool}({escaped})")])
    };
    rules.filter_map(text).flatten().collect()
}

/// The answers of a person who trusted the project at `root` as it is, for `agent`.
#[cfg(test)]
pub(crate) fn of_folder(agent: SessionAgent, root: &Path) -> Answers {
    let things = things_of(agent, root, root).into_iter();
    things.map(|thing| (thing.id, true)).collect()
}

#[cfg(test)]
#[path = "allowed_tests.rs"]
mod tests;
