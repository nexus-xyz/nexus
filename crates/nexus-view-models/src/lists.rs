//! The order of a sidebar list and how much of it shows: a dragged order, a drop, the one list of sections and projects,
//! and the first five rows. No row type: a caller passes ids, keys or a way to read them.

/// `items` arranged by `order`, the person's own (by `key`): pinned first; in each part, the ones `order` does not name
/// first, as they came, then the named ones in `order`'s order. A new item so shows on top.
pub fn arrange<T, K: AsRef<str>>(
    items: &mut [T],
    order: &[String],
    pinned: impl Fn(&T) -> bool,
    key: impl Fn(&T) -> K,
) {
    // Stable: what `order` does not name keeps the order it came in.
    items.sort_by_cached_key(|item| {
        let key = key(item);
        let rank = order.iter().position(|one| one == key.as_ref()).map_or(0, |at| at + 1);
        (!pinned(item), rank)
    });
}

/// The project's order after the `dragged` sessions were dropped on `target`, before it or `after` it. Several land
/// together at the spot, in `dragged`'s order. `listed` is the order on screen; a session not in it (one
/// back from a group put aside, or from the archive) joins it there. None when nothing moves: a target not listed, a
/// drop on one of them, or one where they already are.
pub fn moved_all(listed: &[&str], dragged: &[&str], target: &str, after: bool) -> Option<Vec<String>> {
    if dragged.is_empty() || dragged.contains(&target) || !listed.contains(&target) {
        return None;
    }
    let mut order: Vec<&str> = listed.to_vec();
    order.retain(|id| !dragged.contains(id));
    let to = order.iter().position(|id| *id == target)? + usize::from(after);
    order.splice(to..to, dragged.iter().copied());
    (order != listed).then(|| order.into_iter().map(str::to_string).collect())
}

/// `order`, a list's new order, with each session `before` named and `order` does not put back after the one it
/// followed in `before` (or on top). `moved_all` orders only the rows on screen; this keeps the place of a session the
/// project lent to a section (or put aside), so it comes back there.
pub fn keep_missing(before: &[String], mut order: Vec<String>) -> Vec<String> {
    for (at, id) in before.iter().enumerate() {
        if order.contains(id) {
            continue;
        }
        let to = before[..at]
            .iter()
            .rev()
            .find_map(|prev| order.iter().position(|one| one == prev))
            .map_or(0, |found| found + 1);
        order.insert(to, id.clone());
    }
    order
}

/// The sessions a project lists before "Show N more".
pub const PER_PROJECT: usize = 5;

/// Which of a project's rows show, in their order, and how many wait behind "Show N more". `keep[i]`: row `i` needs
/// the person, runs or is open, so it always shows, past the five too. The rest fill what is left of the five in list
/// order. `expanded`: the person pressed "Show N more", and every row shows.
pub fn limited(keep: &[bool], expanded: bool) -> (Vec<bool>, usize) {
    if expanded || keep.len() <= PER_PROJECT {
        return (vec![true; keep.len()], 0);
    }
    let mut room = PER_PROJECT.saturating_sub(keep.iter().filter(|kept| **kept).count());
    let shown: Vec<bool> = keep
        .iter()
        .map(|kept| {
            *kept || {
                let fits = room > 0;
                room = room.saturating_sub(1);
                fits
            }
        })
        .collect();
    let hidden = shown.iter().filter(|shown| !**shown).count();
    (shown, hidden)
}

/// For each top row of a tree (its rows' depth, in tree order, and whether each must stay in sight), whether its family
/// must: [`limited`]'s `keep`.
pub fn keep_families(rows: impl IntoIterator<Item = (usize, bool)>) -> Vec<bool> {
    let mut keep: Vec<bool> = Vec::new();
    for (depth, stays) in rows {
        match keep.last_mut() {
            Some(family) if depth > 0 => *family |= stays,
            _ => keep.push(stays),
        }
    }
    keep
}

/// For each row of a tree (its depth, in tree order), whether it shows: its top row's place in `shown` ([`limited`]).
pub fn in_shown_family(depths: impl IntoIterator<Item = usize>, shown: &[bool]) -> Vec<bool> {
    let mut top = 0;
    depths
        .into_iter()
        .enumerate()
        .map(|(at, depth)| {
            if depth == 0 && at > 0 {
                top += 1;
            }
            shown.get(top).copied().unwrap_or(true)
        })
        .collect()
}

/// The new design's one list: `sections` and `projects` (keys, each in its own order) in the `saved` mixed order. With
/// none saved, the sections come first and then the projects, as the old sidebar drew them. A key saved but gone (a
/// deleted section or project) drops out; one not saved yet (a new one) goes to the end, sections before projects.
pub fn mixed(saved: &[String], sections: &[String], projects: &[String]) -> Vec<String> {
    let all = || sections.iter().chain(projects);
    if saved.is_empty() {
        return all().cloned().collect();
    }
    let here: std::collections::HashSet<&str> = all().map(String::as_str).collect();
    let mut seen = std::collections::HashSet::new();
    let kept = saved
        .iter()
        .filter(|key| here.contains(key.as_str()) && seen.insert(key.as_str()));
    let kept: Vec<String> = kept.cloned().collect();
    let new = all()
        .filter(|key| !seen.contains(key.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    kept.into_iter().chain(new).collect()
}

/// The key a section's sessions keep their order under, beside the projects' (`Groups::session_order`).
pub fn section_key(id: &str) -> String {
    format!("section:{id}")
}
