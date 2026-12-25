//! The core protocol's `projectTrust` operations: what a project runs by itself, and the person's answers about it
//! (`crate::claude_trust` has the rules).
//!
//! An answer names what the person saw. So a yes to the project takes in the things it names and nothing else: an agent
//! that writes a hook while the question is on screen gets no yes for it.

use std::path::{Path, PathBuf};

use nexus_protocol::project_trust::{
    AnswerProjectTrustArgs, GetProjectTrustArgs, ProjectTrust, TrustKind, TrustState, TrustThing,
};

use super::{Found, Problem};
use crate::Workbench;
use crate::claude_trust::allowed::{self, AGENTS, Answers, leaves_out_one, things_of};
use crate::claude_trust::repository::Repository;
use crate::claude_trust::things::{Kind, Thing};
use crate::event::{Project, SessionAgent};

/// More things than this are counted, not listed: a repository can hold any number of them.
const LISTED: usize = 300;

/// The folder that the question is about.
struct Asked {
    project: Project,
    folder: PathBuf,
    /// Someone else's pull request is checked out in it.
    outside: bool,
}

fn asked(workbench: &Workbench, project: &str, session: Option<&str>) -> Found<Asked> {
    let known = workbench.store().project(project).map_err(Problem::failed)?;
    let project = known.ok_or_else(|| Problem::argument("project", "This computer has no such project."))?;
    let Some(session) = session else {
        return Ok(Asked {
            folder: PathBuf::from(&project.path),
            project,
            outside: false,
        });
    };
    let record = workbench.record(session).map_err(Problem::failed)?;
    if record.summary.project_id != project.id {
        return Err(Problem::argument("session", "This session is not one of the project."));
    }
    let worktree = workbench.worktree_of(&record);
    Ok(Asked {
        folder: workbench.session_folder(session)?,
        project,
        outside: worktree.is_some_and(|worktree| worktree.review.is_some()),
    })
}

/// Everything that each agent would run by itself there.
fn found(asked: &Asked) -> Vec<(SessionAgent, Thing)> {
    let root = Path::new(&asked.project.path);
    let of = |agent: SessionAgent| things_of(agent, root, &asked.folder).into_iter();
    AGENTS
        .iter()
        .flat_map(|agent| of(*agent).map(move |thing| (*agent, thing)))
        .collect()
}

/// Takes in what a trusted project already has a yes for: its folder with an answer from before single things were asked
/// about, and with `ask_remote` its main branch ([`allowed::answers`]). The agents are asked about side by side, so a
/// remote that does not answer costs one wait.
fn take_in(workbench: &Workbench, asked: &Asked, ask_remote: bool) -> Found<()> {
    let read = &|agent| allowed::answers(workbench, agent, &asked.project, &asked.folder, ask_remote);
    let read: Vec<crate::Result<Answers>> = std::thread::scope(|scope| {
        let started: Vec<_> = AGENTS.iter().map(|agent| scope.spawn(move || read(*agent))).collect();
        let lost = |_| Err("Nexus could not read the project's settings.".to_string());
        started
            .into_iter()
            .map(|agent| agent.join().unwrap_or_else(lost))
            .collect()
    });
    read.into_iter()
        .try_for_each(|answers| answers.map(drop))
        .map_err(Problem::failed)
}

fn kind(kind: Kind) -> TrustKind {
    match kind {
        Kind::Hook => TrustKind::Hook,
        Kind::Server => TrustKind::Server,
        Kind::Allow => TrustKind::Rule,
        Kind::Plugin => TrustKind::Plugin,
        Kind::Skill => TrustKind::Skill,
        Kind::Setting => TrustKind::Setting,
    }
}

/// The things as the person sees them: one that several agents run is there once, and the new ones come first.
fn rows(found: Vec<(SessionAgent, Thing)>, answers: &Answers) -> Vec<TrustThing> {
    let mut rows: Vec<TrustThing> = Vec::new();
    for (agent, thing) in found {
        let id = Some(thing.id).filter(|id| !id.is_empty());
        let agent = agent.as_str().to_string();
        let same = |row: &&mut TrustThing| row.id == id && row.file == thing.file && row.text == thing.text;
        if let Some(row) = rows.iter_mut().find(same) {
            if !row.agents.contains(&agent) {
                row.agents.push(agent);
            }
            continue;
        }
        rows.push(TrustThing {
            allowed: id.as_ref().and_then(|id| answers.get(id).copied()),
            id,
            kind: kind(thing.kind),
            text: thing.text,
            file: thing.file,
            agents: vec![agent],
        });
    }
    rows.sort_by_key(|row| row.allowed.is_some());
    rows
}

fn trust_of(workbench: &Workbench, asked: &Asked, ask_remote: bool) -> Found<ProjectTrust> {
    let id = &asked.project.id;
    let trusted = workbench.project_trust(id).map_err(Problem::failed)?;
    let said = workbench.store().claude_trust_answer(id).map_err(Problem::failed)?;
    let state = match (asked.outside, trusted) {
        (true, _) => TrustState::OutsidePullRequest,
        (false, None) => TrustState::Unanswered,
        (false, Some(true)) => TrustState::Trusted,
        (false, Some(false)) => TrustState::KeptOff,
    };
    if state == TrustState::Trusted {
        take_in(workbench, asked, ask_remote)?;
    }
    let repository = Repository::of(Path::new(&asked.project.path));
    let found = found(asked);
    let confirmed = workbench.confirmed_trust(id).map_err(Problem::failed)? == Some(true);
    let known = {
        let things: Vec<Thing> = found.iter().map(|(_, thing)| thing.clone()).collect();
        allowed::that_count(&workbench.store(), &repository, confirmed, &things).map_err(Problem::failed)?
    };
    let mut all_or_nothing: Vec<String> = found
        .iter()
        .filter(|(agent, _)| !leaves_out_one(*agent))
        .map(|(agent, _)| agent.as_str().to_string())
        .collect();
    all_or_nothing.dedup();
    let mut things = rows(found, &known);
    let more = things.len().saturating_sub(LISTED);
    things.truncate(LISTED);
    Ok(ProjectTrust {
        project: id.clone(),
        by_organization: trusted == Some(true) && said.is_none(),
        unconfirmed: trusted == Some(true) && !confirmed,
        state,
        things,
        more: u32::try_from(more).unwrap_or(u32::MAX),
        all_or_nothing,
    })
}

/// `getProjectTrust`, off the async threads: it can ask the repository's remote what its main branch has.
pub(super) fn get(workbench: &Workbench, args: &GetProjectTrustArgs) -> Found<ProjectTrust> {
    trust_of(
        workbench,
        &asked(workbench, &args.project, args.session.as_deref())?,
        true,
    )
}

/// `answerProjectTrust`. It keeps the whole answer or none of it.
pub(super) fn answer(workbench: &Workbench, args: &AnswerProjectTrustArgs) -> Found<ProjectTrust> {
    let asked = asked(workbench, &args.project, args.session.as_deref())?;
    if asked.outside {
        let why = "The branch of an outside pull request never loads its settings.";
        return Err(Problem::argument("session", why));
    }
    if args.trusted.is_none() && args.allow.is_empty() && args.keep_off.is_empty() {
        return Err(Problem::argument("trusted", "The answer says nothing."));
    }
    let now = found(&asked);
    for (param, ids) in [("allow", &args.allow), ("keepOff", &args.keep_off)] {
        let there = |id: &String| !id.is_empty() && now.iter().any(|(_, thing)| thing.id == *id);
        if !ids.iter().all(there) {
            let why = "The project's settings changed since you read them. Look at them again.";
            return Err(Problem::argument(param, why));
        }
    }
    if args.allow.iter().any(|id| args.keep_off.contains(id)) {
        return Err(Problem::argument(
            "keepOff",
            "One thing cannot be allowed and kept off.",
        ));
    }
    let id = &asked.project.id;
    let trusted = match args.trusted {
        Some(trusted) => trusted,
        None => workbench.project_trust(id).map_err(Problem::failed)? == Some(true),
    };
    if !trusted && !args.allow.is_empty() {
        let why = "Trust the project first. Nothing of it runs until then.";
        return Err(Problem::argument("trusted", why));
    }
    let repository = Repository::of(Path::new(&asked.project.path));
    {
        let store = workbench.store();
        let keep = || -> crate::Result<()> {
            if args.trusted == Some(true) {
                // The person said which things may run, so the first start takes in nothing by itself.
                store.set_adopted(Path::new(&asked.project.path))?;
            }
            store.answer_things(&repository, args.keep_off.iter().map(String::as_str), false)?;
            store.answer_things(&repository, args.allow.iter().map(String::as_str), true)?;
            match args.trusted {
                Some(trusted) => store.set_claude_trust(id, trusted),
                None => Ok(()),
            }
        };
        store.at_once(keep).map_err(Problem::failed)?;
    }
    trust_of(workbench, &asked, false)
}
