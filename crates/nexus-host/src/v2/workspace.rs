//! The operations on a session's folder ([`nexus_workbench::workspace`]), for `calls.rs` and `commands.rs`, and the
//! watch of its changes.

use std::time::Duration;

use nexus_protocol::args::{Empty, WatchAnswer};
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::hello::Limits;
use nexus_protocol::ops::{self, Operation};
use nexus_protocol::workspace::SessionChanges;
use nexus_workbench::session_feed::Moved;
use nexus_workbench::workspace::{ChangesFeed, Problem, total};
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::time::Instant;

use super::calls::{Answer, Client, args, failed, ok, read};
use super::watch::{Over, Pushes};

/// A watch looks at the files this often, for what no event of the session tells: an editor's or a command's change.
pub(super) const LOOK_EVERY: Duration = Duration::from_secs(3);
/// Events come fast while an agent works. Two looks are at least this far apart.
const LOOK_GAP: Duration = Duration::from_secs(1);
/// In a large repository a look takes long. The files then rest for this many times as long.
const LOOK_REST: u32 = 4;

/// A limit that this host always states.
pub(super) fn most(limit: Option<u32>) -> u32 {
    limit.unwrap_or(u32::MAX)
}

pub(super) fn refused(problem: Problem) -> ErrorObject {
    let mut error = ErrorObject::new(problem.code, problem.message);
    if let Some(param) = problem.param {
        error = error.with_param(param);
    }
    let details = problem.details.into_iter();
    details.fold(error, |error, (name, value)| error.with_detail(name, value))
}

/// Whether a call reads a session's folder.
pub(super) fn is_read(name: &str) -> bool {
    [
        ops::ListSessionFiles::INFO.name,
        ops::SearchSessionFiles::INFO.name,
        ops::ReadSessionFile::INFO.name,
        ops::ReadSessionOutput::INFO.name,
        ops::ListSessionDiffs::INFO.name,
        ops::GetSessionChanges::INFO.name,
        ops::GetSessionDiff::INFO.name,
        ops::GetSessionGit::INFO.name,
    ]
    .contains(&name)
}

impl Client {
    pub(super) async fn read_workspace(&self, call: Call) -> Answer {
        let workbench = self.workbench();
        let Limits {
            file_bytes,
            diff_bytes,
            folder_entries,
            search_matches,
            changed_files,
            ..
        } = self.limits;
        match call.call.as_str() {
            name if name == ops::ListSessionFiles::INFO.name => {
                let args = args::<ops::ListSessionFiles>(call.args)?;
                self.held(&args.session).await?;
                let answer = workbench.list_session_files(args, most(folder_entries)).await;
                ok::<ops::ListSessionFiles>(&answer.map_err(refused)?)
            }
            name if name == ops::SearchSessionFiles::INFO.name => {
                let args = args::<ops::SearchSessionFiles>(call.args)?;
                self.held(&args.session).await?;
                let answer = workbench.search_session_files(args, most(search_matches)).await;
                ok::<ops::SearchSessionFiles>(&answer.map_err(refused)?)
            }
            name if name == ops::ReadSessionFile::INFO.name => {
                let args = args::<ops::ReadSessionFile>(call.args)?;
                self.held(&args.session).await?;
                let answer = workbench.read_session_file(args, most(file_bytes)).await;
                ok::<ops::ReadSessionFile>(&answer.map_err(refused)?)
            }
            name if name == ops::ReadSessionOutput::INFO.name => {
                let args = args::<ops::ReadSessionOutput>(call.args)?;
                self.held(&args.session).await?;
                let answer = workbench.read_session_output(args, most(file_bytes)).await;
                ok::<ops::ReadSessionOutput>(&answer.map_err(refused)?)
            }
            name if name == ops::ListSessionDiffs::INFO.name => {
                let args = args::<ops::ListSessionDiffs>(call.args)?;
                self.held(&args.session).await?;
                let answer = workbench.session_diffs(args, most(changed_files), most(diff_bytes));
                ok::<ops::ListSessionDiffs>(&answer.await.map_err(refused)?)
            }
            name if name == ops::GetSessionChanges::INFO.name => {
                let args = args::<ops::GetSessionChanges>(call.args)?;
                self.held(&args.session).await?;
                let answer = workbench.session_changes(args, most(changed_files)).await;
                ok::<ops::GetSessionChanges>(&answer.map_err(refused)?)
            }
            name if name == ops::GetSessionDiff::INFO.name => {
                let args = args::<ops::GetSessionDiff>(call.args)?;
                self.held(&args.session).await?;
                let answer = workbench.session_diff_of(args, most(diff_bytes)).await;
                ok::<ops::GetSessionDiff>(&answer.map_err(refused)?)
            }
            _ => {
                let args = args::<ops::GetSessionGit>(call.args)?;
                self.held(&args.session).await?;
                let answer = workbench.session_git(&args.session, args.repo.as_deref()).await;
                ok::<ops::GetSessionGit>(&answer.map_err(refused)?)
            }
        }
    }

    pub(super) async fn write_file(&self, call: Call) -> Answer {
        let args = args::<ops::WriteSessionFile>(call.args)?;
        self.held(&args.session).await?;
        let session = args.session.clone();
        let written = self
            .workbench()
            .write_session_file(args, most(self.limits.file_bytes))
            .await;
        // The session's other watches look now.
        self.server.hub.moved(Moved::Session(session));
        ok::<ops::WriteSessionFile>(&written.map_err(refused)?)
    }

    pub(super) async fn delete_file(&self, call: Call) -> Answer {
        let args = args::<ops::DeleteSessionFile>(call.args)?;
        self.held(&args.session).await?;
        let session = args.session.clone();
        let deleted = self.workbench().delete_session_file(args).await;
        // As after a write.
        self.server.hub.moved(Moved::Session(session));
        deleted.map_err(refused)?;
        ok::<ops::DeleteSessionFile>(&Empty {})
    }

    pub(super) async fn run_git(&self, call: Call) -> Answer {
        let args = args::<ops::RunSessionGit>(call.args)?;
        self.held(&args.session).await?;
        let repo = args.repo.as_deref();
        let done = self.workbench().run_session_git(&args.session, repo, args.action).await;
        self.server.hub.moved(Moved::Session(args.session));
        ok::<ops::RunSessionGit>(&done.map_err(refused)?)
    }

    pub(super) async fn open_pull_request(&self, call: Call) -> Answer {
        let args = args::<ops::OpenSessionPullRequest>(call.args)?;
        self.held(&args.session).await?;
        let session = args.session.clone();
        let opened = self.server.api.open_session_pull_request(args).await;
        self.server.hub.moved(Moved::Session(session));
        ok::<ops::OpenSessionPullRequest>(&opened.map_err(refused)?)
    }
}

/// The subscription of `watchSessionChanges`: the whole list, again after each change.
pub(super) async fn watch(
    client: &Client,
    call: Call,
    pushes: &Pushes,
    mut moves: broadcast::Receiver<Moved>,
) -> Result<(), Over> {
    let Call { id, args: given, .. } = call;
    let mut commands = client.running.folder_commands();
    let opened = async {
        client.reachable()?;
        let args = args::<ops::WatchSessionChanges>(given)?;
        let session = args.session.clone();
        client.held(&session).await?;
        let feed = ChangesFeed::new(args);
        let (feed, files) = look(client, feed).await?;
        Ok::<_, ErrorObject>((session, feed, files?))
    };
    let (session, mut feed, mut files) = match opened.await {
        Ok(opened) => opened,
        Err(error) => return pushes.answer(id, Err(error)).await,
    };
    let answer = ok::<ops::WatchSessionChanges>(&WatchAnswer { sub: pushes.sub });
    pushes.answer(id, answer).await?;
    let mut rest = Duration::ZERO;
    loop {
        if let Some(files) = files.take() {
            client.running.answered_on_folder(&session).await;
            let total = total(&files);
            let size = most(client.limits.changed_files).max(1) as usize;
            let pages = files.len().div_ceil(size).max(1);
            let mut left = files.into_iter();
            for page in 1..=pages {
                let changes = SessionChanges {
                    session: session.clone(),
                    reset: page == 1,
                    more: page < pages,
                    files: left.by_ref().take(size).collect(),
                    total,
                };
                pushes.send("sessionChanges", &changes).await?;
            }
        }
        let gap = tokio::time::sleep(rest.max(LOOK_GAP));
        let look_again = tokio::time::sleep(rest.max(LOOK_EVERY));
        tokio::pin!(gap, look_again);
        let mut moved = false;
        loop {
            tokio::select! {
                () = &mut look_again => break,
                () = &mut gap, if moved => break,
                // What this client did itself shows at once.
                Ok(()) = commands.changed() => break,
                now = moves.recv() => match now {
                    Ok(Moved::Session(id)) => moved |= id == session,
                    Ok(Moved::Every) | Err(RecvError::Lagged(_)) => moved = true,
                    Ok(Moved::Text(_) | Moved::Projects | Moved::Clone) => {}
                    Err(RecvError::Closed) => return Err(Over),
                },
            }
        }
        if let Err(error) = still_there(client, &session).await {
            return Err(pushes.end(error).await);
        }
        let started = Instant::now();
        match look(client, feed).await {
            Ok((same, found)) => {
                feed = same;
                files = match found {
                    Ok(files) => files,
                    // Such as a git command that holds a lock. The next look says.
                    Err(error) if error.code == "server_error" => None,
                    Err(error) => return Err(pushes.end(error).await),
                };
            }
            Err(error) => return Err(pushes.end(error).await),
        }
        rest = started.elapsed() * LOOK_REST;
    }
}

type Look = Answer<Option<Vec<nexus_protocol::workspace::ChangedFile>>>;

/// Looks once. The outer error is a fault that ends a watch.
async fn look(client: &Client, mut feed: ChangesFeed) -> Answer<(ChangesFeed, Look)> {
    read(client.workbench(), move |workbench| {
        let found = feed.next(workbench).map_err(refused);
        Ok((feed, found))
    })
    .await
}

/// Why a watch of `session` ends, when it does.
pub(super) async fn still_there(client: &Client, session: &str) -> Answer<()> {
    client.reachable()?;
    let id = session.to_owned();
    read(client.workbench(), move |workbench| {
        if workbench.holds_session(&id).map_err(failed)? {
            return Ok(());
        }
        Err(match workbench.has_session(&id).map_err(failed)? {
            true => ErrorObject::new("access_revoked", "This Nexus host shows the session no more."),
            false => ErrorObject::new("session_deleted", "The session was deleted."),
        })
    })
    .await
}
