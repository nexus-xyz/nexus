//! Gateway's routes for the organization's teams: the list and the tree, one team, its members, the people still
//! pending, a team's budget and a person's default team.
//!
//! Not [`crate::team`], which is presence and the team-visible sessions. Each path is named once here. The caller
//! sends the call with its own transport and reads the answer as it always did. Every segment is encoded with
//! [`segment`], as the teams page always encoded its own.

use crate::url::segment;

/// `GET`: the organization's teams, flat. `POST`: create one.
pub const TEAMS: &str = "/v1/teams";
/// `GET`: the organization's teams as a tree, with their members and pending invitations.
pub const TREE: &str = "/v1/teams?tree=1";
/// `GET`: everyone pending in any team.
pub const PENDING: &str = "/v1/teams/pending";
/// `PUT`: set this person's default team (`team`).
pub const DEFAULT_TEAM: &str = "/v1/people/me/default-team";

/// `GET`: one team, with its members. `PUT`: change it.
pub fn team(slug: &str) -> String {
    format!("{TEAMS}/{}", segment(slug))
}

/// `DELETE`: remove one team. `cascade` removes the teams under it too.
pub fn remove(slug: &str, cascade: bool) -> String {
    let cascade = if cascade { "?cascade=1" } else { "" };
    format!("{TEAMS}/{}{cascade}", segment(slug))
}

/// `POST`: add a member to one team.
pub fn members(slug: &str) -> String {
    format!("{TEAMS}/{}/members", segment(slug))
}

/// `DELETE`: take one member out of one team.
pub fn member(slug: &str, user_id: &str) -> String {
    format!("{TEAMS}/{}/members/{}", segment(slug), segment(user_id))
}

/// `GET`: one team's budget.
pub fn budget(slug: &str) -> String {
    format!("{TEAMS}/{}/budget", segment(slug))
}

/// `DELETE`: cancel everything pending for one email address.
pub fn cancel_pending_email(email: &str) -> String {
    format!("{PENDING}?email={}", segment(email))
}

/// `DELETE`: cancel one pending entry.
pub fn cancel_pending_entry(id: &str) -> String {
    format!("{PENDING}?id={}", segment(id))
}

#[cfg(test)]
#[path = "org_teams_tests.rs"]
mod tests;
