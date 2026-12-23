use super::*;

/// How a team's row is drawn in the tree: each level gets its own weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// A top-level team.
    Band,
    /// A second-level team.
    Head,
    /// A third-level team, or a team with nothing under it.
    Area,
    /// Deeper: it hangs off a tree guide.
    Leaf,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Line {
    /// The team's index in the flattened tree.
    pub(super) row: usize,
    pub(super) kind: Kind,
    /// `Some(open)` when teams sit under it, so it folds.
    pub(super) fold: Option<bool>,
    /// Indent steps below the top-level teams.
    pub(super) indent: usize,
    /// The last leaf under its parent: its guide stops at its middle.
    pub(super) last: bool,
}

/// The tree as indented rows. `rows` is the flattened tree (parents first); `folded` holds the slugs folded shut.
pub(super) fn layout(rows: &[TreeRow], folded: &HashSet<String>) -> Vec<Line> {
    let mut lines = Vec::new();
    let top = rows.iter().map(|row| row.depth).min().unwrap_or(1);
    place(rows, 0, rows.len(), top, folded, &mut lines);
    lines
}

/// The teams under `rows[at]`, at any depth.
fn below(rows: &[TreeRow], at: usize) -> usize {
    rows[at + 1..]
        .iter()
        .take_while(|row| row.depth > rows[at].depth)
        .count()
}

fn fold(rows: &[TreeRow], at: usize, under: usize, folded: &HashSet<String>) -> Option<bool> {
    (under > 0).then(|| !folded.contains(&rows[at].slug))
}

/// Lay out the teams in `rows[start..end]` as indented rows; a folded team skips the teams under it.
fn place(rows: &[TreeRow], start: usize, end: usize, top: usize, folded: &HashSet<String>, out: &mut Vec<Line>) {
    let mut at = start;
    while at < end {
        let under = below(rows, at);
        let depth = rows[at].depth.saturating_sub(top);
        let next = at + 1 + under;
        out.push(Line {
            row: at,
            kind: match depth {
                0 => Kind::Band,
                1 => Kind::Head,
                2 => Kind::Area,
                _ => Kind::Leaf,
            },
            fold: fold(rows, at, under, folded),
            indent: depth,
            last: next >= end || rows[next].depth < rows[at].depth,
        });
        at += if under > 0 && folded.contains(&rows[at].slug) {
            1 + under
        } else {
            1
        };
    }
}
