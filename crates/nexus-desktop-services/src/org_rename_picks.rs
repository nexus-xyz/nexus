//! An organization rename's merge of folder picks, when both handles have sidebar groups (#2099 step 4).
//!
//! A pick puts a folder in a Gateway project (`gateway_links`); a drop takes it out (`gateway_drops`). Each has a
//! revision (`gateway_link_revs`, `gateway_drops`) from its handle's counter (`pick_rev`). The window sends picks and
//! drops at those revisions, and the Code store keeps the higher one per folder. The store's link rows are keyed by
//! the handle and don't move with the rename's scope move: the old handle's stay under it (#2381).
//!
//! The merge, under the groups file's lock:
//! - a folder the new handle has no pick or drop for takes the old handle's, at its revision; the new handle has no
//!   row for it, so the window's send writes one;
//! - the new handle's own picks and drops win, and take new revisions above both counters, so the window sends them
//!   again and they replace the new handle's older rows;
//! - the picks leave the old handle, so a later sign-in has nothing to merge again.

use serde_json::{Map, Value};

const LINKS: &str = "gateway_links";
const LINKED_AT: &str = "gateway_linked_at";
const REVS: &str = "gateway_link_revs";
const DROPS: &str = "gateway_drops";
const PICK_REV: &str = "pick_rev";
const PICK_FIELDS: [&str; 5] = [LINKS, LINKED_AT, REVS, DROPS, PICK_REV];

/// Merge `from`'s picks into `to`, and take them out of `from`. False when `from` has none.
pub(crate) fn merge(from: &mut Value, to: &mut Value) -> bool {
    let (Some(from), Some(to)) = (from.as_object_mut(), to.as_object_mut()) else {
        return false;
    };
    let old: Vec<String> = folders(from);
    if old.is_empty() {
        return false;
    }
    let base = counter(from).max(counter(to));
    let next = renumber(to, base);
    let own: Vec<String> = folders(to);
    for folder in old.iter().filter(|folder| !own.contains(folder)) {
        for field in [LINKS, LINKED_AT, REVS, DROPS] {
            if let Some(value) = map(from, field).and_then(|map| map.get(folder)).cloned() {
                map_mut(to, field).insert(folder.clone(), value);
            }
        }
    }
    to.insert(PICK_REV.into(), Value::from(next));
    for field in PICK_FIELDS {
        from.remove(field);
    }
    true
}

/// The folders with a pick or a drop.
fn folders(groups: &Map<String, Value>) -> Vec<String> {
    let mut folders: Vec<String> = [LINKS, DROPS]
        .into_iter()
        .filter_map(|field| map(groups, field))
        .flat_map(|map| map.keys().cloned())
        .collect();
    folders.sort();
    folders.dedup();
    folders
}

/// The handle's counter: its `pick_rev`, or its highest revision when an older file has none.
fn counter(groups: &Map<String, Value>) -> u64 {
    let revs = [REVS, DROPS]
        .into_iter()
        .filter_map(|field| map(groups, field))
        .flat_map(|map| map.values().filter_map(Value::as_u64));
    revs.chain(groups.get(PICK_REV).and_then(Value::as_u64))
        .max()
        .unwrap_or(0)
}

/// Give each of `groups`' picks and drops a new revision above `base`, in their old order. Answers the last one.
fn renumber(groups: &mut Map<String, Value>, base: u64) -> u64 {
    let rev_of = |groups: &Map<String, Value>, folder: &str| {
        [REVS, DROPS]
            .into_iter()
            .filter_map(|field| map(groups, field)?.get(folder)?.as_u64())
            .next()
            .unwrap_or(0)
    };
    let mut order: Vec<(u64, String)> = folders(groups)
        .into_iter()
        .map(|folder| (rev_of(groups, &folder), folder))
        .collect();
    order.sort();
    let mut next = base;
    for (_, folder) in order {
        next += 1;
        let linked = map(groups, LINKS).is_some_and(|links| links.contains_key(&folder));
        let field = if linked { REVS } else { DROPS };
        map_mut(groups, field).insert(folder, Value::from(next));
    }
    next
}

fn map<'a>(groups: &'a Map<String, Value>, field: &str) -> Option<&'a Map<String, Value>> {
    groups.get(field).and_then(Value::as_object)
}

fn map_mut<'a>(groups: &'a mut Map<String, Value>, field: &str) -> &'a mut Map<String, Value> {
    let entry = groups
        .entry(field.to_owned())
        .or_insert_with(|| Value::Object(Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(Map::new());
    }
    entry.as_object_mut().expect("an object")
}
