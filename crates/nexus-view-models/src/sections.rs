//! Which section of the sidebar a session's row is in. A section holds sessions from any project. A linked session goes
//! where the session that started it goes, so a family is never cut in two.

use std::collections::HashMap;

/// The section session `id`'s row is drawn in: its family's. `filed` names the section the person put a session in.
/// `parents` holds only listed parents, `known` every known one, both by child.
/// The family's listed top decides, unless a session above it that is not listed (archived, put aside) is in a
/// section: then the highest such one does, so a family stays where it was when its parent is archived alone.
pub fn section_of<'a>(
    filed: impl Fn(&str) -> Option<&'a str>,
    parents: &HashMap<&str, &str>,
    known: &HashMap<&str, &str>,
    id: &str,
) -> Option<&'a str> {
    let top = family_top(parents, id);
    let mut above = None;
    let mut at: &str = top;
    // A family is a few levels deep; the bound stops a loop in a broken list.
    for _ in 0..=known.len() {
        let Some(parent) = known.get(at) else { break };
        at = parent;
        above = filed(at).or(above);
    }
    above.or_else(|| filed(top))
}

/// The highest listed session above `id` through listed parents (`id` itself when its parent is not listed).
fn family_top<'a>(parents: &HashMap<&'a str, &'a str>, id: &'a str) -> &'a str {
    let mut at = id;
    for _ in 0..=parents.len() {
        match parents.get(at) {
            Some(parent) => at = parent,
            None => break,
        }
    }
    at
}
