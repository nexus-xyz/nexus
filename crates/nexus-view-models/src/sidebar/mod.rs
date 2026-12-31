//! The sidebar: the person's sections and projects with their sessions, then the sessions put aside and the archived
//! ones. [`Sidebar::of`] works it out from the protocol's rows; a view draws it as it is.

mod arrangement;
mod state;

use std::collections::{HashMap, HashSet};

use nexus_protocol::rows::{Project, SessionKind, SessionRow};
use nexus_protocol::wire::Time;
use nexus_session_types::attention::{self, Activity, Attention, Mark};
use nexus_session_types::event::ThreadStatus;
use nexus_session_types::session_tree::{Link, session_tree};

pub use arrangement::{Arrangement, DEFAULT_SECTION, DEFAULT_SECTION_NAME, Move, PutAside, Section};
pub use state::State;

use crate::families::{self, Family};
use crate::lists;
use crate::row::{self, millis};
use crate::sections::section_of;

/// What the sidebar is worked out from.
#[derive(Debug, Clone, Copy)]
pub struct Input<'a> {
    /// The session list's rows, in any order.
    pub sessions: &'a [SessionRow],
    /// The projects, in any order.
    pub projects: &'a [Project],
    pub arrangement: &'a Arrangement,
    /// The session on screen.
    pub open: Option<&'a str>,
    /// What the find field holds. A search folds nothing, and finds the sessions put aside in their place.
    pub query: &'a str,
    /// Milliseconds since 1970.
    pub now: i64,
}

/// The sidebar, top to bottom.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sidebar {
    pub groups: Vec<Group>,
    /// Snoozed sessions, in the order a project lists them. Empty in a search.
    pub snoozed: Vec<Row>,
    /// In the same order.
    pub settled: Vec<Row>,
    /// The one that last asked for attention first.
    pub archived: Vec<Row>,
    /// How many sessions wait on the person, for a badge.
    pub needs_you: usize,
}

/// A section or a project, and its rows.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// `section:<id>` or `gw:<id>`: what the person's order and folds name it by.
    pub key: String,
    pub kind: GroupKind,
    /// The section's or the project's id.
    pub id: String,
    pub name: String,
    pub pinned: bool,
    pub folded: bool,
    /// While it is folded: the strongest state behind it.
    pub mark: Option<Mark>,
    /// The rows in sight when the group is open: parents before their subsessions, then the chats.
    pub rows: Vec<Row>,
    /// The families and chats behind "Show N more".
    pub hidden: usize,
    /// Whether the list is cut when it is not shown whole: "Show less" would hide rows.
    pub cut: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupKind {
    Section,
    Project,
}

/// One session.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: String,
    pub kind: SessionKind,
    pub title: String,
    /// Its name, as a small tag beside the title. None: it has none.
    pub name: Option<String>,
    /// The server keeps a name for it. False, on an older server: do not offer one.
    pub keeps_name: bool,
    /// The coding agent that works in it, as the server names it ("claude"). None: a chat.
    pub agent: Option<String>,
    /// How far it is indented: 0 at the top, one more under each parent.
    pub depth: usize,
    pub mark: Mark,
    /// The state, for the row's tooltip and a screen reader. None at rest.
    pub state: Option<State>,
    pub open: bool,
    pub pinned: bool,
    /// The server keeps a pin, a snooze and a settle for it. False, on an older server: do not offer them. What this
    /// device already keeps still counts, and the person can take it back.
    pub keeps_listing: bool,
    /// The line under a session that another one handed its work to: "from a Claude session".
    pub from: Option<String>,
    /// Its subsessions are folded.
    pub folded: bool,
    /// What it says of its subsessions, folded or not.
    pub family: Family,
}

impl Sidebar {
    pub fn of(input: Input<'_>) -> Sidebar {
        Reading::new(input).sidebar()
    }

    /// When the sidebar changes with no change in its input but the time: the end of the first snooze. None: never.
    /// A view that keeps a sidebar works it out again then.
    pub fn next_wake(input: &Input<'_>) -> Option<i64> {
        let ends = |row: &SessionRow| input.arrangement.put_aside(row).snoozed_until;
        input
            .sessions
            .iter()
            .filter_map(ends)
            .filter(|until| *until > input.now)
            .min()
    }
}

/// A project's key.
pub fn project_key(id: &str) -> String {
    format!("gw:{id}")
}

/// The input, with what the rules look up by id.
struct Reading<'a> {
    input: Input<'a>,
    searching: bool,
    /// Every session but the archived ones: pinned first, then the one the person last acted on.
    listed: Vec<&'a SessionRow>,
    /// `listed` by id.
    by_id: HashMap<&'a str, &'a SessionRow>,
    projects: HashMap<&'a str, &'a Project>,
}

impl<'a> Reading<'a> {
    fn new(input: Input<'a>) -> Reading<'a> {
        let mut listed: Vec<&SessionRow> = input.sessions.iter().filter(|row| !row.archived).collect();
        // What an agent does never moves a row, so its last activity does not count.
        listed.sort_by_cached_key(|row| {
            let acted = row.acted_at.as_ref().unwrap_or(&row.created_at);
            (
                !input.arrangement.pinned(row),
                std::cmp::Reverse(millis(acted)),
                &row.id,
            )
        });
        Reading {
            input,
            searching: !input.query.trim().is_empty(),
            by_id: listed.iter().map(|row| (row.id.as_str(), *row)).collect(),
            listed,
            projects: input
                .projects
                .iter()
                .map(|project| (project.id.as_str(), project))
                .collect(),
        }
    }

    fn sidebar(&self) -> Sidebar {
        let waiting = |row: &&&SessionRow| self.state(row).0 == Some(Attention::Needs);
        let mut archived: Vec<&SessionRow> = self.input.sessions.iter().filter(|row| row.archived).collect();
        archived.sort_by_cached_key(|row| latest_first(row.attention_at.as_ref().unwrap_or(&row.updated_at), row));
        let archived = if self.searching { Vec::new() } else { archived };
        Sidebar {
            groups: self.groups(),
            snoozed: self.put_aside(Aside::Snoozed),
            settled: self.put_aside(Aside::Settled),
            archived: archived.into_iter().map(|row| self.flat(row)).collect(),
            needs_you: self.listed.iter().filter(waiting).count(),
        }
    }

    fn groups(&self) -> Vec<Group> {
        let arrangement = self.input.arrangement;
        let kept: Vec<&SessionRow> = self
            .listed
            .iter()
            .copied()
            .filter(|row| {
                if self.searching {
                    self.found(row)
                } else {
                    self.aside(row).is_none()
                }
            })
            .collect();
        let known: HashMap<&str, &str> = self.parents(self.input.sessions.iter());
        let ids: HashSet<&str> = kept.iter().map(|row| row.id.as_str()).collect();
        let mut parents = self.parents(kept.iter().copied());
        parents.retain(|_, parent| ids.contains(parent));
        let filed = |id: &str| {
            let section = arrangement.in_section.get(id)?;
            arrangement
                .sections
                .iter()
                .map(|one| one.id.as_str())
                .find(|one| one == section)
        };

        let mut sections: Vec<(&str, &str, Vec<&SessionRow>)> = arrangement
            .sections
            .iter()
            .map(|section| (section.id.as_str(), section.name.as_str(), Vec::new()))
            .collect();
        if !sections.iter().any(|(id, ..)| *id == DEFAULT_SECTION) {
            sections.push((DEFAULT_SECTION, DEFAULT_SECTION_NAME, Vec::new()));
        }
        let mut in_project: HashMap<&str, Vec<&SessionRow>> = HashMap::new();
        for row in &kept {
            let project = row.project.as_deref().filter(|id| self.projects.contains_key(id));
            let section = section_of(filed, &parents, &known, &row.id);
            match (section, project) {
                (None, Some(project)) => in_project.entry(project).or_default().push(row),
                (section, _) => {
                    let section = section.unwrap_or(DEFAULT_SECTION);
                    if let Some((.., rows)) = sections.iter_mut().find(|(id, ..)| *id == section) {
                        rows.push(row);
                    }
                }
            }
        }

        // An empty section still shows, to file sessions in. The default one has nothing to say while it is empty.
        sections.retain(|(id, _, rows)| !rows.is_empty() || (!self.searching && *id != DEFAULT_SECTION));
        let mut projects: Vec<&Project> = self
            .input
            .projects
            .iter()
            .filter(|project| {
                !self.searching
                    || in_project.contains_key(project.id.as_str())
                    || (self.listed.iter().all(|row| row.project.as_ref() != Some(&project.id))
                        && crate::find::matches(self.input.query, &[&project.name]))
            })
            .collect();
        // By name, as Gateway lists them. The store puts a new project last, so the order is worked out here.
        projects.sort_by_key(|project| (&project.name, &project.id));
        let order = &arrangement.group_order;
        lists::arrange(
            &mut projects,
            order,
            |project| arrangement.pinned_projects.contains(&project.id),
            |project| project_key(&project.id),
        );

        let mut groups: HashMap<String, Group> = HashMap::new();
        let mut section_keys = Vec::new();
        for (id, name, rows) in sections {
            let key = lists::section_key(id);
            section_keys.push(key.clone());
            groups.insert(key.clone(), self.group(key, GroupKind::Section, id, name, rows));
        }
        let mut project_keys = Vec::new();
        for project in projects {
            let key = project_key(&project.id);
            project_keys.push(key.clone());
            let rows = in_project.remove(project.id.as_str()).unwrap_or_default();
            groups.insert(
                key.clone(),
                self.group(key, GroupKind::Project, &project.id, &project.name, rows),
            );
        }
        lists::mixed(order, &section_keys, &project_keys)
            .iter()
            .filter_map(|key| groups.remove(key))
            .collect()
    }

    fn group(&self, key: String, kind: GroupKind, id: &str, name: &str, rows: Vec<&'a SessionRow>) -> Group {
        let arrangement = self.input.arrangement;
        let (mut chats, mut rows): (Vec<_>, Vec<_>) = rows.into_iter().partition(|row| row.kind == SessionKind::Chat);
        // A search lists what it found, not the dragged order.
        if let Some(order) = arrangement.session_order.get(&key).filter(|_| !self.searching) {
            let pinned = |row: &&SessionRow| arrangement.pinned(row);
            lists::arrange(&mut rows, order, pinned, |row| &row.id);
        }
        // A question moves a chat, and so does its answer. A new name or model does not: only `updated_at` tells of those.
        chats.sort_by_cached_key(|row| {
            let used = row.acted_at.iter().chain(&row.attention_at).max_by_key(|at| millis(at));
            latest_first(used.unwrap_or(&row.updated_at), row)
        });
        let tree = self.tree(&rows);
        let folded = !self.searching && arrangement.folded.contains(&key);
        let mark = folded
            .then(|| {
                let marks = tree.iter().map(|(row, _)| row).chain(&chats);
                attention::loudest(marks.map(|row| self.state(row).1))
            })
            .flatten();

        let families_kept = lists::keep_families(tree.iter().map(|(row, depth)| (*depth, self.stays(row))));
        let all = self.searching || arrangement.show_all.contains(&key);
        let (shown, hidden) = lists::limited(&families_kept, all);
        // The chats have five places of their own.
        let keep: Vec<bool> = chats.iter().map(|row| self.is_open(row)).collect();
        let (chats_shown, chats_hidden) = lists::limited(&keep, all);
        // Nothing, when the list fits or all that would go must stay in sight.
        let cut = if all {
            lists::limited(&families_kept, false).1 + lists::limited(&keep, false).1 > 0
        } else {
            hidden + chats_hidden > 0
        };
        let in_sight = lists::in_shown_family(tree.iter().map(|(_, depth)| *depth), &shown);

        let facts: Vec<(usize, bool, bool)> = tree
            .iter()
            .map(|(row, depth)| (*depth, row.open_prompts > 0, self.folds(row)))
            .collect();
        let (unfolded, families) = families::drawn(&facts);
        let sessions = tree
            .iter()
            .zip(families)
            .zip(in_sight.iter().zip(&unfolded))
            .filter(|(_, (in_sight, unfolded))| **in_sight && **unfolded)
            .map(|(((row, depth), family), _)| self.row(row, *depth, family));
        let chats = chats.iter().zip(chats_shown).filter(|(_, shown)| *shown);
        let rows = sessions.chain(chats.map(|(row, _)| self.flat(row))).collect();
        Group {
            pinned: kind == GroupKind::Project && arrangement.pinned_projects.contains(id),
            key,
            kind,
            id: id.to_owned(),
            name: name.to_owned(),
            folded,
            mark,
            rows,
            hidden: hidden + chats_hidden,
            cut,
        }
    }

    /// `rows` with each subsession after its parent, and its depth.
    fn tree(&self, rows: &[&'a SessionRow]) -> Vec<(&'a SessionRow, usize)> {
        let links: HashMap<&str, Link> = rows
            .iter()
            .map(|row| {
                let link = Link {
                    parent: self.parent(row),
                    project: row.project.as_deref().unwrap_or(""),
                    archived: row.archived,
                };
                (row.id.as_str(), link)
            })
            .collect();
        let by_id: HashMap<&str, &SessionRow> = rows.iter().map(|row| (row.id.as_str(), *row)).collect();
        let ids: Vec<&str> = rows.iter().map(|row| row.id.as_str()).collect();
        session_tree(&ids, &links)
            .into_iter()
            .filter_map(|row| by_id.get(row.id).map(|session| (*session, row.depth)))
            .collect()
    }

    fn row(&self, row: &SessionRow, depth: usize, family: Family) -> Row {
        let (attention, mark) = self.state(row);
        let title = match row.title.trim() {
            "" => "New session",
            title => title,
        };
        Row {
            id: row.id.clone(),
            kind: row.kind.clone(),
            title: title.to_owned(),
            name: row.name.clone().filter(|name| !name.is_empty()),
            keeps_name: row.name.is_some(),
            agent: row.agent.clone(),
            depth,
            mark,
            state: State::of(row, attention, mark),
            open: self.is_open(row),
            pinned: self.input.arrangement.pinned(row),
            keeps_listing: row.listing.is_some(),
            from: row.handoff_from.as_ref().map(state::handoff_line),
            folded: family.children > 0 && self.folds(row),
            family,
        }
    }

    fn flat(&self, row: &SessionRow) -> Row {
        self.row(row, 0, Family::default())
    }

    /// The sessions put aside in `group`, each subsession under its parent. A search finds them in their place instead.
    fn put_aside(&self, group: Aside) -> Vec<Row> {
        if self.searching {
            return Vec::new();
        }
        let rows: Vec<&SessionRow> = self
            .listed
            .iter()
            .copied()
            .filter(|row| self.aside(row) == Some(group))
            .collect();
        let tree = self.tree(&rows);
        let facts: Vec<(usize, bool, bool)> = tree
            .iter()
            .map(|(row, depth)| (*depth, row.open_prompts > 0, self.folds(row)))
            .collect();
        let (unfolded, families) = families::drawn(&facts);
        tree.iter()
            .zip(families)
            .zip(unfolded)
            .filter(|(_, unfolded)| *unfolded)
            .map(|(((row, depth), family), _)| self.row(row, *depth, family))
            .collect()
    }

    /// Where `row` is put aside: where its top session put aside is, so a parent takes its subsessions along and
    /// brings them back with it, or else where people put `row` itself.
    fn aside(&self, row: &'a SessionRow) -> Option<Aside> {
        let mut line = vec![row];
        while let Some(parent) = self
            .parent(line[line.len() - 1])
            .and_then(|id| self.by_id.get(id).copied())
        {
            if line.iter().any(|seen| seen.id == parent.id) {
                break;
            }
            line.push(parent);
        }
        line.iter().rev().find_map(|row| self.own_aside(row))
    }

    /// Where people put `row` aside. An open snoozed session stays in its place while it is on screen. A settled
    /// one stays settled, so to open it does not undo that. One that comes back by itself is not aside
    /// ([`Arrangement::follow`]).
    fn own_aside(&self, row: &SessionRow) -> Option<Aside> {
        let aside = self.input.arrangement.put_aside(row);
        if aside.snoozed_until.is_some_and(|until| until > self.input.now) {
            (!self.is_open(row)).then_some(Aside::Snoozed)
        } else {
            aside.settled.then_some(Aside::Settled)
        }
    }

    /// What `row` tells the person, and its mark.
    fn state(&self, row: &SessionRow) -> (Option<Attention>, Mark) {
        let status = row::status(row);
        let activity = Activity {
            status,
            updated_at: millis(&row.updated_at),
            listed_at: row.attention_at.as_ref().map(millis),
        };
        // The person reads the open session as it moves.
        let attention = if self.is_open(row) && status == ThreadStatus::Idle {
            None
        } else {
            attention::attention_of(
                &activity,
                row::limit(row),
                self.input.arrangement.seen.get(&row.id),
                false,
            )
        };
        let waits = row.background.as_ref().is_some_and(|background| background.waits);
        let mark = attention::mark_of(Some(status), attention);
        let mark = attention::with_background(mark, attention, waits);
        (attention, attention::with_wake(mark, attention, row.wake.is_some()))
    }

    /// Whether `row` shows past the first five: it is open or pinned, needs the person or runs.
    fn stays(&self, row: &SessionRow) -> bool {
        self.is_open(row)
            || self.input.arrangement.pinned(row)
            || matches!(self.state(row).1, Mark::You | Mark::Running)
    }

    fn found(&self, row: &SessionRow) -> bool {
        let project = row.project.as_deref().and_then(|id| self.projects.get(id));
        let project = project.map_or("", |project| &project.name);
        crate::find::matches(self.input.query, &[&row.title, project])
    }

    fn is_open(&self, row: &SessionRow) -> bool {
        self.input.open == Some(row.id.as_str())
    }

    fn folds(&self, row: &SessionRow) -> bool {
        !self.searching && self.input.arrangement.folded_sessions.contains(&row.id)
    }

    /// The session `row` sits under: the one that started it, unless the person detached it.
    fn parent(&self, row: &'a SessionRow) -> Option<&'a str> {
        row.parent
            .as_deref()
            .filter(|_| !self.input.arrangement.detached.contains(&row.id))
    }

    fn parents(&self, rows: impl Iterator<Item = &'a SessionRow>) -> HashMap<&'a str, &'a str> {
        rows.filter_map(|row| Some((row.id.as_str(), self.parent(row)?)))
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Aside {
    Snoozed,
    Settled,
}

fn latest_first(at: &Time, row: &SessionRow) -> (std::cmp::Reverse<i64>, String) {
    (std::cmp::Reverse(millis(at)), row.id.clone())
}
