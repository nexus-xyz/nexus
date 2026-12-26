//! The core protocol's `ownSessionWorktrees`: sessions that work in folders of an app that this one took the place of
//! become the owners of these folders. It deletes nothing and has no way back.
//!
//! After it a delete of the session takes the folder, so everything is proven first: the other app does not run, the
//! folder is a worktree of the session's repository, and no other session owns it.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use nexus_protocol::own_worktrees::{
    LeftToTheOther, OtherAppsPart, OwnSessionWorktreesAnswer, OwnSessionWorktreesArgs, SessionToOwn,
};

use super::{Found, Problem};
use crate::cleanup::{real, repository_of};
use crate::event::{Project, Worktree};
use crate::owner::StoreOwner;
use crate::store::Store;
use crate::{Result, Workbench, git, reader, worktree_repo};

/// Two calls at once could both find a folder that nobody owns.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// `ownSessionWorktrees`.
pub async fn own_session_worktrees(
    workbench: &Workbench,
    args: OwnSessionWorktreesArgs,
) -> Found<OwnSessionWorktreesAnswer> {
    workbench.off_thread(move |workbench| own_all(workbench, args)).await
}

fn own_all(workbench: &Workbench, args: OwnSessionWorktreesArgs) -> Found<OwnSessionWorktreesAnswer> {
    let data = PathBuf::from(&args.other_data);
    // A wrong path has no lock either, and would read as an app that does not run.
    if !data.is_absolute() || !data.is_dir() {
        return Err(Problem::argument(
            "otherData",
            "There is no such folder on this computer.",
        ));
    }
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let _not_running =
        StoreOwner::take_from_another(&data).map_err(|reason| Problem::of("other_app_running", "otherData", reason))?;
    let theirs = reader::open_reading_in(&data);
    let mut answer = OwnSessionWorktreesAnswer::default();
    for SessionToOwn { session, was } in args.sessions {
        let left = |what, reason| LeftToTheOther {
            session: session.clone(),
            what,
            reason,
        };
        if let Err(reason) = own(workbench, &session) {
            answer.left.push(left(OtherAppsPart::Folder, reason));
            continue;
        }
        if let Some(was) = was.filter(|was| *was != session)
            && let Err(reason) = take_saved_points(workbench, &theirs, &session, &was)
        {
            answer.left.push(left(OtherAppsPart::SavedPoints, reason));
        }
        answer.owned.push(session);
    }
    Ok(answer)
}

/// Makes the borrowed folder of `session` its own. A session that borrows none stays as it is.
fn own(workbench: &Workbench, session: &str) -> Result<()> {
    let record = workbench.record(session)?;
    let Some(worktree) = record.summary.worktree.filter(|worktree| worktree.borrowed) else {
        return Ok(());
    };
    let dir = Path::new(&worktree.path);
    if let Some(owner) = other_session(workbench, session, dir, Worktree::is_own)? {
        return Err(format!("The session {owner} owns {} already.", worktree.path));
    }
    let project = workbench.store().project(&record.summary.project_id)?;
    let repo = repository(&project, dir)?;
    // git keeps its entry of a folder that is gone, and a delete then takes only that entry.
    if dir.exists() {
        git::own_linked_worktree(&repo, dir)?;
    }
    change(workbench, session, |worktree| worktree.borrowed = false)
}

/// Keeps that a delete of `session` also takes the saved points under `was`, its id in the other app's store `theirs`.
fn take_saved_points(workbench: &Workbench, theirs: &Result<Option<Store>>, session: &str, was: &str) -> Result<()> {
    if !is_session_id(was) {
        return Err(format!("{was:?} is not the id of a session."));
    }
    if workbench.store().thread(was)?.is_some() {
        return Err(format!("{was} is another session of this app."));
    }
    let theirs = match theirs {
        Ok(Some(store)) => store,
        Ok(None) => return Err("The other app's folder has no sessions to compare with.".into()),
        Err(error) => return Err(format!("The other app's sessions can't be read ({error}).")),
    };
    let (ours, other) = (workbench.record(session)?, theirs.thread(was)?);
    let other = other.ok_or_else(|| format!("The other app has no session {was}."))?;
    let folder = |worktree: Option<Worktree>| worktree.map(|worktree| PathBuf::from(worktree.path));
    let (Some(dir), Some(other_dir)) = (folder(ours.summary.worktree), folder(other.summary.worktree)) else {
        return Err(format!("{was} and this session do not both have a worktree."));
    };
    let project = workbench.store().project(&ours.summary.project_id)?;
    let repo = repository(&project, &dir)?;
    let other_repo = repository(&theirs.project(&other.summary.project_id)?, &other_dir)?;
    if real(&dir) != real(&other_dir) || real(&repo) != real(&other_repo) {
        return Err(format!("{was} worked in another folder of the other app."));
    }
    change(workbench, session, |worktree| worktree.was = Some(was.to_owned()))
}

/// The repository where a session of `project` with the worktree `dir` has its saved points.
fn repository(project: &Option<Project>, dir: &Path) -> Result<PathBuf> {
    let project = project.as_ref().ok_or("The session's project is gone.")?;
    repository_of(&worktree_repo(Path::new(&project.path), dir))
}

/// The id names git refs, so nothing in it may lead to the refs of another one.
fn is_session_id(id: &str) -> bool {
    id.strip_prefix("t_").is_some_and(|rest| {
        (8..=64).contains(&rest.len()) && rest.bytes().all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
    })
}

/// It is no activity: the session keeps its place in the list.
fn change(workbench: &Workbench, session: &str, change: impl FnOnce(&mut Worktree)) -> Result<()> {
    let changed = workbench.change_at(session, false, |record| {
        if let Some(worktree) = record.summary.worktree.as_mut() {
            change(worktree);
        }
    });
    changed.map(|_| ())
}

/// Another session, of any organization, whose worktree is at `dir` and is as `such` says.
fn other_session(
    workbench: &Workbench,
    session: &str,
    dir: &Path,
    such: impl Fn(&Worktree) -> bool,
) -> Result<Option<String>> {
    let rows = workbench.reader().with_db(|db| {
        let read = || -> rusqlite::Result<Vec<(String, String)>> {
            let mut query = db.prepare("select id, worktree from threads where worktree is not null")?;
            query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?.collect()
        };
        read().map_err(|error| error.to_string())
    })?;
    let dir = real(dir);
    let found = rows.into_iter().find(|(id, worktree)| {
        let worktree = Worktree::from_store(worktree);
        id != session && worktree.is_some_and(|worktree| such(&worktree) && real(Path::new(&worktree.path)) == dir)
    });
    Ok(found.map(|(id, _)| id))
}

/// Another session that borrows the folder at `dir`, which `session` owns. While there is one, the folder stays.
pub(crate) fn borrower(workbench: &Workbench, session: &str, dir: &Path) -> Result<Option<String>> {
    other_session(workbench, session, dir, |worktree| worktree.borrowed)
}
