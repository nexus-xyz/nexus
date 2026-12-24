//! A window's unsaved changes that a read of the groups would replace, kept by comparison: what the window has now
//! against the groups as it last read or saved them. An organization rename's move needs it: a save that fails while
//! the move holds the file keeps the change on screen, and the window then reads the moved groups
//! (`workspace/sidebar_groups.rs`, `GroupsState::reload_with`).

use std::collections::{BTreeMap, BTreeSet};

use super::Groups;

impl Groups {
    /// Applies onto these groups, as read now, each change that `mine` made to `read`: the same organization's groups as
    /// the window last read or saved them. A key `mine` changed takes `mine`'s value, or goes when `mine` removed it. A
    /// key `mine` left as read keeps these groups' value. An order `mine` changed takes `mine`'s order.
    ///
    /// The folder picks are not compared here: [`Groups::keep_picks`] keeps those, with their revisions.
    pub fn keep_changes(&mut self, read: &Groups, mine: &Groups) {
        by_id(&mut self.projects, &read.projects, &mine.projects, |project| {
            &project.id
        });
        by_id(&mut self.sections, &read.sections, &mine.sections, |section| {
            &section.id
        });
        by_key(&mut self.filed, &read.filed, &mine.filed);
        by_key(&mut self.session_order, &read.session_order, &mine.session_order);
        by_key(&mut self.in_section, &read.in_section, &mine.in_section);
        whole(&mut self.project_order, &read.project_order, &mine.project_order);
        whole(&mut self.gateway_order, &read.gateway_order, &mine.gateway_order);
        whole(&mut self.mixed_order, &read.mixed_order, &mine.mixed_order);
        by_key(&mut self.gateway_pins, &read.gateway_pins, &mine.gateway_pins);
        members(&mut self.gateway_hidden, &read.gateway_hidden, &mine.gateway_hidden);
        members(
            &mut self.gateway_run_here,
            &read.gateway_run_here,
            &mine.gateway_run_here,
        );
        by_key(&mut self.gateway_run_on, &read.gateway_run_on, &mine.gateway_run_on);
        by_key(
            &mut self.gateway_machines,
            &read.gateway_machines,
            &mine.gateway_machines,
        );
        by_key(
            &mut self.gateway_server_links,
            &read.gateway_server_links,
            &mine.gateway_server_links,
        );
        members(
            &mut self.import_dismissed,
            &read.import_dismissed,
            &mine.import_dismissed,
        );
    }
}

/// Each key whose value `mine` changed from `read` takes `mine`'s value, or goes when `mine` removed it.
fn by_key<V: Clone + PartialEq>(to: &mut BTreeMap<String, V>, read: &BTreeMap<String, V>, mine: &BTreeMap<String, V>) {
    for key in read.keys().chain(mine.keys()) {
        match (read.get(key), mine.get(key)) {
            (before, now) if before == now => {}
            (_, Some(now)) => {
                to.insert(key.clone(), now.clone());
            }
            (_, None) => {
                to.remove(key);
            }
        }
    }
}

/// Each member `mine` added to `read` joins, and each it took out leaves.
fn members(to: &mut BTreeSet<String>, read: &BTreeSet<String>, mine: &BTreeSet<String>) {
    for added in mine.difference(read) {
        to.insert(added.clone());
    }
    for removed in read.difference(mine) {
        to.remove(removed);
    }
}

/// `mine`'s list when it changed from `read`.
fn whole(to: &mut Vec<String>, read: &[String], mine: &[String]) {
    if mine != read {
        *to = mine.to_vec();
    }
}

/// A list of items with ids: each item `mine` removed leaves, and each it added or changed takes `mine`'s value. An
/// added item goes at the end. When `mine` moved items that `read` also has, `mine`'s order wins, and the items only
/// `to` has follow in their own order.
fn by_id<T: Clone + PartialEq>(to: &mut Vec<T>, read: &[T], mine: &[T], id: fn(&T) -> &String) {
    let has = |list: &[T], key: &String| list.iter().any(|item| id(item) == key);
    for item in read.iter().filter(|item| !has(mine, id(item))) {
        to.retain(|kept| id(kept) != id(item));
    }
    for item in mine {
        if read.iter().find(|before| id(before) == id(item)) == Some(item) {
            continue;
        }
        match to.iter_mut().find(|kept| id(kept) == id(item)) {
            Some(kept) => *kept = item.clone(),
            None => to.push(item.clone()),
        }
    }
    // The order of the items both lists have: an item added or removed alone is no move.
    let shared = |list: &[T], other: &[T]| {
        list.iter()
            .filter(|item| has(other, id(item)))
            .map(|item| id(item).clone())
            .collect::<Vec<_>>()
    };
    if shared(mine, read) != shared(read, mine) {
        let mut ordered: Vec<T> = mine
            .iter()
            .filter_map(|item| to.iter().find(|kept| id(kept) == id(item)).cloned())
            .collect();
        ordered.extend(to.iter().filter(|kept| !has(mine, id(kept))).cloned());
        *to = ordered;
    }
}

#[cfg(test)]
#[path = "project_groups_keep_tests.rs"]
mod tests;
