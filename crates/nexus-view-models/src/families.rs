//! Linked sessions in a sidebar tree: what a parent's row says of the rows under it, and what a fold hides. The tree's
//! order is `nexus_session_types::session_tree`.

/// For each row of `rows` (ids in tree order, with their depths), its family: the top-level session it hangs under
/// (itself at the top level) and the family's last row. A session dropped on a family lands before its top or after
/// its last row, never inside it (`session_drag.rs`).
pub fn families<'a>(rows: &[(&'a str, usize)]) -> Vec<(&'a str, &'a str)> {
    let mut families = Vec::with_capacity(rows.len());
    let mut start = 0;
    while start < rows.len() {
        let end = rows[start + 1..]
            .iter()
            .position(|(_, depth)| *depth == 0)
            .map_or(rows.len(), |next| start + 1 + next);
        let (top, last) = (rows[start].0, rows[end - 1].0);
        families.extend(std::iter::repeat_n((top, last), end - start));
        start = end;
    }
    families
}

/// What a parent's row says about the subsessions under it (board P2's "⌄ Refactor checkout totals ? 3").
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Family {
    /// Its subsessions listed under it, one level down: every one not archived and not put aside, finished or not.
    pub children: usize,
    /// A subsession anywhere under it (a child, a grandchild…) waits on the person: an approval or a question.
    pub needs_you_below: bool,
}

/// For each row of a tree (its depth, in tree order, and whether it waits on the person), what its row says of the
/// rows under it: how many are its own children, and whether any of them or theirs waits on the person.
pub fn family_summaries(rows: &[(usize, bool)]) -> Vec<Family> {
    let mut summaries = vec![Family::default(); rows.len()];
    // The rows above the current one that it sits under, nearest last.
    let mut above: Vec<usize> = Vec::new();
    for (at, (depth, waits)) in rows.iter().enumerate() {
        while above.last().is_some_and(|parent| rows[*parent].0 >= *depth) {
            above.pop();
        }
        if let Some(parent) = above.last() {
            summaries[*parent].children += 1;
        }
        if *waits {
            for parent in &above {
                summaries[*parent].needs_you_below = true;
            }
        }
        above.push(at);
    }
    summaries
}

/// For each row of a tree (its depth, in tree order, and whether the person folded it), whether it is drawn: nothing
/// under a folded row is, however deep. The folded row itself stays.
pub fn unfolded(rows: &[(usize, bool)]) -> Vec<bool> {
    let mut hidden_under: Option<usize> = None;
    rows.iter()
        .map(|(depth, folded)| {
            if let Some(top) = hidden_under {
                if *depth > top {
                    return false;
                }
                hidden_under = None;
            }
            if *folded {
                hidden_under = Some(*depth);
            }
            true
        })
        .collect()
}

/// A tree as the sidebar draws it. For each row (its depth, in tree order, whether it waits on the person, and whether
/// the person folded it): whether it shows, and what it says of its subsessions. The summaries are taken before the
/// fold, so a folded parent still counts its children and still shows a grandchild that waits. A row with no children
/// never folds.
pub fn drawn(rows: &[(usize, bool, bool)]) -> (Vec<bool>, Vec<Family>) {
    let summaries = family_summaries(
        &rows
            .iter()
            .map(|(depth, waits, _)| (*depth, *waits))
            .collect::<Vec<_>>(),
    );
    let folds: Vec<(usize, bool)> = rows
        .iter()
        .zip(&summaries)
        .map(|((depth, _, folded), family)| (*depth, *folded && family.children > 0))
        .collect();
    (unfolded(&folds), summaries)
}
