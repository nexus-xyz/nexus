//! Where a Gateway project's repositories are on this computer. A link ties one Gateway project and one of its
//! repositories to a local project (a folder in `projects`). Local sessions keep their local `project_id`; the link
//! only tells the desktop's sidebar which Gateway project's group they show in.
//!
//! Links are kept per Gateway and organization (`gateway`), so a folder can belong to a project in each. The desktop
//! makes the automatic ones, by git remote, and replaces them all at once; a link the person makes later (`manual`)
//! is never replaced by that.
//!
//! A pick (a manual link) and a drop carry the revision the desktop's groups file gave them (`rev`), which grows with
//! each pick or drop. The writers of the window, its links and an agent's action reach the store in any order, so each
//! write applies only when it is newer than what the store has for that folder: by revision, then by time. A pick or
//! drop from before revisions has revision 0, so any later one wins over it.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::store::sql;

pub(crate) const SCHEMA: &str = "
create table if not exists project_links (
  gateway text not null,
  gateway_project_id text not null,
  repo_key text not null,
  local_project_id text not null,
  manual integer not null default 0,
  linked_at integer not null,
  rev integer not null default 0,
  primary key (gateway, gateway_project_id, local_project_id)
);
create table if not exists project_link_drops (
  gateway text not null,
  local_project_id text not null,
  dropped_at integer not null,
  rev integer not null default 0,
  primary key (gateway, local_project_id)
);
";

/// One link: a Gateway project's repository, in a local project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectLink {
    pub gateway_project_id: String,
    /// The repository both name, as `host/owner/name` in lower case.
    pub repo_key: String,
    pub local_project_id: String,
    /// Made by the person, not by matching remotes: an automatic refresh keeps it.
    #[serde(default)]
    pub manual: bool,
    /// When it was made (ms since 1970).
    pub linked_at: i64,
    /// A pick's revision in the desktop's groups file. 0 for an automatic link, or a pick from before revisions.
    #[serde(default)]
    pub rev: i64,
}

/// A folder the person took out of a Gateway project, at its revision in the desktop's groups file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkDrop {
    pub local_project_id: String,
    pub rev: i64,
}

impl ProjectLink {
    /// The order of a pick against another pick or a drop of its folder: by revision, then by time.
    fn order(&self) -> (i64, i64) {
        (self.rev, self.linked_at)
    }
}

/// The links kept for `gateway`, in a stable order.
pub(crate) fn read(db: &Connection, gateway: &str) -> crate::Result<Vec<ProjectLink>> {
    let mut statement = db
        .prepare(
            "select gateway_project_id, repo_key, local_project_id, manual, linked_at, rev from project_links
             where gateway = ?1 order by gateway_project_id, local_project_id",
        )
        .map_err(sql)?;
    let rows = statement
        .query_map([gateway], |row| {
            Ok(ProjectLink {
                gateway_project_id: row.get(0)?,
                repo_key: row.get(1)?,
                local_project_id: row.get(2)?,
                manual: row.get::<_, i64>(3)? != 0,
                linked_at: row.get(4)?,
                rev: row.get(5)?,
            })
        })
        .map_err(sql)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sql)
}

/// The links to any of `projects` (Gateway project ids) kept for Gateway `gateway` (its URL), in any of its
/// organizations: a link's key starts with the Gateway's URL ([`read`]), and a project id names one project there.
pub(crate) fn to_projects(db: &Connection, gateway: &str, projects: &[String]) -> crate::Result<Vec<ProjectLink>> {
    let prefix = format!("{}|", gateway.trim_end_matches('/'));
    let mut statement = db
        .prepare(
            "select gateway_project_id, repo_key, local_project_id, manual, linked_at, rev from project_links
             where substr(gateway, 1, length(?1)) = ?1 and gateway_project_id = ?2
             order by local_project_id",
        )
        .map_err(sql)?;
    let mut links = Vec::new();
    for project in projects {
        let rows = statement
            .query_map(params![prefix, project], |row| {
                Ok(ProjectLink {
                    gateway_project_id: row.get(0)?,
                    repo_key: row.get(1)?,
                    local_project_id: row.get(2)?,
                    manual: row.get::<_, i64>(3)? != 0,
                    linked_at: row.get(4)?,
                    rev: row.get(5)?,
                })
            })
            .map_err(sql)?;
        links.extend(rows.collect::<Result<Vec<_>, _>>().map_err(sql)?);
    }
    Ok(links)
}

/// Whether local project `local` is a Gateway project's own copy here: the person put it in one (a manual link), in
/// any Gateway. A folder that only shares a repository with a project (an automatic link) is not.
pub(crate) fn own_copy(db: &Connection, local: &str) -> crate::Result<bool> {
    db.query_row(
        "select exists(select 1 from project_links where local_project_id = ?1 and manual = 1)",
        [local],
        |row| row.get(0),
    )
    .map_err(sql)
}

/// Whether local project `local` is in a Gateway project of the ledger's `scope` (`gateway|organization`). Links name
/// their Gateway with the person between the two (`gateway|person|organization`).
pub(crate) fn in_gateway_project(db: &Connection, local: &str, scope: &str) -> crate::Result<bool> {
    if parts_of(scope).is_none() {
        return Ok(false);
    }
    let mut stmt = db
        .prepare("select distinct gateway from project_links where local_project_id = ?1")
        .map_err(sql)?;
    let keys = stmt.query_map([local], |row| row.get::<_, String>(0)).map_err(sql)?;
    for key in keys {
        if names(&key.map_err(sql)?, scope) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The Gateway, without a trailing `/`, and the organization of the ledger's `scope`. None: the local workspace.
fn parts_of(scope: &str) -> Option<(&str, &str)> {
    let (gateway, org) = scope.rsplit_once('|').filter(|(gateway, _)| !gateway.is_empty())?;
    Some((gateway.trim_end_matches('/'), org))
}

/// Whether a link's key is of `scope`'s Gateway and organization, whoever the person is.
fn names(key: &str, scope: &str) -> bool {
    let Some((gateway, org)) = parts_of(scope) else {
        return false;
    };
    let mut parts = key.rsplitn(3, '|');
    parts.next() == Some(org) && parts.next().is_some() && parts.next() == Some(gateway)
}

/// What an app on the engine changes of a folder's place in the organization's projects. An app keeps no groups file
/// here, so the store orders the change itself: after every pick and drop that it has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloudChange {
    /// The folder becomes the person's own copy of `project`.
    Link {
        scope: String,
        person: String,
        project: String,
    },
    /// The folder leaves its project, whoever put it there.
    Unlink { scope: String },
}

/// What Nexus keeps for every agent in a project, for a session in the person's own copy of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CloudInstructions {
    pub text: Option<String>,
    /// What the person must know, such as that Nexus could not be reached.
    pub notice: Option<String>,
}

/// The keys of `scope` that have a pick, with the pick.
fn picks(db: &Connection, scope: &str) -> crate::Result<Vec<(String, ProjectLink)>> {
    let mut keys = db
        .prepare("select distinct gateway from project_links where manual = 1")
        .map_err(sql)?;
    let keys = keys.query_map([], |row| row.get::<_, String>(0)).map_err(sql)?;
    let mut picks = Vec::new();
    for key in keys {
        let key = key.map_err(sql)?;
        if names(&key, scope) {
            let manual = read(db, &key)?.into_iter().filter(|link| link.manual);
            picks.extend(manual.map(|link| (key.clone(), link)));
        }
    }
    Ok(picks)
}

/// The Gateway project of `scope` that each local project is the person's own copy of, by the local project's id: its
/// newest pick. An automatic link only shares a repository, so it is not one ([`own_copy`]).
pub(crate) fn cloud_projects(db: &Connection, scope: &str) -> crate::Result<HashMap<String, String>> {
    let mut picks = picks(db, scope)?;
    picks.sort_by_key(|(_, link)| link.order());
    let newest = picks.into_iter();
    Ok(newest
        .map(|(_, link)| (link.local_project_id, link.gateway_project_id))
        .collect())
}

/// Makes `change` for local project `local`, whose repository is `repo_key`, at time `at`. The Desktop app's window can
/// send its older picks and drops again: they have an earlier order, so this change stays.
pub(crate) fn change_cloud(
    db: &Connection,
    local: &str,
    repo_key: &str,
    change: &CloudChange,
    at: i64,
) -> crate::Result<()> {
    let tx = db.unchecked_transaction().map_err(sql)?;
    match change {
        CloudChange::Link { scope, person, project } => {
            if cloud_projects(&tx, scope)?.get(local) == Some(project) {
                return Ok(());
            }
            let (gateway, org) = parts_of(scope).ok_or("Sign in to Nexus first.")?;
            let key = format!("{gateway}|{person}|{org}");
            let (rev, at) = after(&tx, &key, local, at)?;
            let link = ProjectLink {
                gateway_project_id: project.clone(),
                repo_key: repo_key.to_owned(),
                local_project_id: local.to_owned(),
                manual: true,
                linked_at: at,
                rev,
            };
            put(&tx, &key, &link)?;
        }
        CloudChange::Unlink { scope } => {
            for (key, _) in picks(&tx, scope)?
                .iter()
                .filter(|(_, link)| link.local_project_id == local)
            {
                let order = after(&tx, key, local, at)?;
                drop_in(&tx, key, local, order)?;
            }
        }
    }
    tx.commit().map_err(sql)
}

/// The order of a change at time `at` that comes after `local`'s pick and drop in `gateway`, also when the clock went
/// back since.
fn after(db: &Connection, gateway: &str, local: &str, at: i64) -> crate::Result<(i64, i64)> {
    let pick = pick_of(db, gateway, local)?.map(|(_, order)| order);
    let last = pick.max(drop_order(db, gateway, local)?);
    Ok(last.map_or((0, at), |(rev, made)| (rev, at.max(made.saturating_add(1)))))
}

/// Replace `gateway`'s automatic links with the automatic ones in `links`, in one transaction. Manual links stay. A
/// manual link in `links` is saved when it is newer than its folder's pick and drop in the store: it moves the folder's
/// earlier pick, if any. One no newer is from a window that hasn't seen a later change, and is left out. The same pick
/// again keeps when it was made. An automatic
/// link that names the same pair as a manual one is dropped. A link that was there keeps when it was made.
///
/// `drops` are the folders the window's groups file took out of their project, each at its revision: each applies as
/// [`drop_manual`] does, so a drop another window made, or a rename's move brought, reaches the store too. The same
/// pick at the same revision takes the repository given: a folder whose remote came back sends its key.
pub(crate) fn replace_automatic(
    db: &Connection,
    gateway: &str,
    links: &[ProjectLink],
    drops: &[LinkDrop],
) -> crate::Result<()> {
    let tx = db.unchecked_transaction().map_err(sql)?;
    let kept = read(&tx, gateway)?;
    tx.execute("delete from project_links where gateway = ?1 and manual = 0", [gateway])
        .map_err(sql)?;
    for drop in drops {
        // A window's drop has no time of its own: its revision orders it.
        drop_in(&tx, gateway, &drop.local_project_id, (drop.rev, 0))?;
    }
    // Each link is checked against the store as it stands, earlier links of this batch included.
    for link in links.iter().filter(|link| link.manual) {
        // The same pick again keeps when it was made, unless a later revision made it again.
        let newer_pick = match pick_of(&tx, gateway, &link.local_project_id)? {
            None => true,
            Some((project, (rev, _))) if project == link.gateway_project_id => {
                if rev == link.rev && rev > 0 {
                    tx.execute(
                        "update project_links set repo_key = ?3
                         where gateway = ?1 and local_project_id = ?2 and manual = 1",
                        params![gateway, link.local_project_id, link.repo_key],
                    )
                    .map_err(sql)?;
                }
                rev < link.rev
            }
            Some((_, order)) => moves(order, link.order()),
        };
        let newer_drop = drop_order(&tx, gateway, &link.local_project_id)?.is_none_or(|drop| drop < link.order());
        if newer_pick && newer_drop {
            put(&tx, gateway, link)?;
        }
    }
    for link in links.iter().filter(|link| !link.manual) {
        let linked_at = kept
            .iter()
            .find(|old| {
                old.gateway_project_id == link.gateway_project_id && old.local_project_id == link.local_project_id
            })
            .map_or(link.linked_at, |old| old.linked_at);
        tx.execute(
            "insert or ignore into project_links
               (gateway, gateway_project_id, repo_key, local_project_id, manual, linked_at)
             values (?1, ?2, ?3, ?4, 0, ?5)",
            params![
                gateway,
                link.gateway_project_id,
                link.repo_key,
                link.local_project_id,
                linked_at
            ],
        )
        .map_err(sql)?;
    }
    tx.commit().map_err(sql)
}

/// Save manual `link`: it moves its folder's earlier manual link in `gateway`, if any.
fn put(db: &Connection, gateway: &str, link: &ProjectLink) -> crate::Result<()> {
    db.execute(
        "delete from project_links where gateway = ?1 and local_project_id = ?2 and manual = 1",
        params![gateway, link.local_project_id],
    )
    .map_err(sql)?;
    db.execute(
        "insert or replace into project_links
           (gateway, gateway_project_id, repo_key, local_project_id, manual, linked_at, rev)
         values (?1, ?2, ?3, ?4, 1, ?5, ?6)",
        params![
            gateway,
            link.gateway_project_id,
            link.repo_key,
            link.local_project_id,
            link.linked_at,
            link.rev
        ],
    )
    .map(drop)
    .map_err(sql)
}

/// The order of `local`'s last drop in `gateway`, if any: by revision, then by time.
fn drop_order(db: &Connection, gateway: &str, local: &str) -> crate::Result<Option<(i64, i64)>> {
    db.query_row(
        "select rev, dropped_at from project_link_drops where gateway = ?1 and local_project_id = ?2",
        params![gateway, local],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()
    .map_err(sql)
}

/// `local`'s pick in `gateway`, if any: its project and its order.
fn pick_of(db: &Connection, gateway: &str, local: &str) -> crate::Result<Option<(String, (i64, i64))>> {
    db.query_row(
        "select gateway_project_id, rev, linked_at from project_links
         where gateway = ?1 and local_project_id = ?2 and manual = 1",
        params![gateway, local],
        |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?))),
    )
    .optional()
    .map_err(sql)
}

/// Whether a pick of another project at `order` moves the folder from its pick at `kept`. A tie moves it: two different
/// picks share an order only from before revisions, in one millisecond, and the later write was the later pick.
fn moves(kept: (i64, i64), order: (i64, i64)) -> bool {
    kept <= order
}

/// The person put local project `link`'s folder in `link`'s project: an agent's action writes it at once, not when the
/// window's next links arrive. It applies unless the store has a newer pick or drop for the folder; it wins a tie, so a
/// pick from before revisions is saved even in its drop's millisecond. The same pick at the same revision is already
/// there: it keeps when it was made, and takes the repository given. Answers whether the store holds it now.
pub(crate) fn put_manual(db: &Connection, gateway: &str, link: &ProjectLink) -> crate::Result<bool> {
    let tx = db.unchecked_transaction().map_err(sql)?;
    let order = link.order();
    let pick = pick_of(&tx, gateway, &link.local_project_id)?;
    if let Some((project, (rev, _))) = &pick
        && *project == link.gateway_project_id
        && *rev == link.rev
        && link.rev > 0
    {
        // The folder's remote may have changed since: its repository follows.
        tx.execute(
            "update project_links set repo_key = ?3 where gateway = ?1 and local_project_id = ?2 and manual = 1",
            params![gateway, link.local_project_id, link.repo_key],
        )
        .map_err(sql)?;
        tx.commit().map_err(sql)?;
        return Ok(true);
    }
    let newest = pick.is_none_or(|(_, kept)| moves(kept, order))
        && drop_order(&tx, gateway, &link.local_project_id)?.is_none_or(|drop| drop <= order);
    if newest {
        put(
            &tx,
            gateway,
            &ProjectLink {
                manual: true,
                ..link.clone()
            },
        )?;
    }
    tx.commit().map_err(sql)?;
    Ok(newest)
}

/// The person took local project `local` out of `gateway`'s project, at revision `rev` and time `at` (ms since 1970):
/// its pick goes unless the store has a newer one, and the drop is kept, so a pick no newer that arrives later is left
/// out. A drop older than the folder's pick changes nothing. Automatic links stay: the next refresh decides those.
/// Answers whether the pick went (or none was there).
pub(crate) fn drop_manual(db: &Connection, gateway: &str, local: &str, rev: i64, at: i64) -> crate::Result<bool> {
    let tx = db.unchecked_transaction().map_err(sql)?;
    let newest = drop_in(&tx, gateway, local, (rev, at))?;
    tx.commit().map_err(sql)?;
    Ok(newest)
}

/// [`drop_manual`] inside the caller's transaction, at `order` (revision, then time).
fn drop_in(tx: &Connection, gateway: &str, local: &str, order: (i64, i64)) -> crate::Result<bool> {
    let newest = pick_of(tx, gateway, local)?.is_none_or(|(_, pick)| pick <= order);
    if !newest {
        return Ok(false);
    }
    tx.execute(
        "delete from project_links where gateway = ?1 and local_project_id = ?2 and manual = 1",
        params![gateway, local],
    )
    .map_err(sql)?;
    if drop_order(tx, gateway, local)?.is_none_or(|drop| drop < order) {
        tx.execute(
            "insert into project_link_drops (gateway, local_project_id, dropped_at, rev) values (?1, ?2, ?3, ?4)
             on conflict (gateway, local_project_id) do update set dropped_at = excluded.dropped_at, rev = excluded.rev",
            params![gateway, local, order.1, order.0],
        )
        .map_err(sql)?;
    }
    Ok(newest)
}

#[cfg(test)]
#[path = "project_links_tests.rs"]
mod tests;
