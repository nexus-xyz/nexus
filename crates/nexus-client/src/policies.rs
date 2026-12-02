//! Gateway's policy routes: the organization's chat rule, each coding agent's rule, a team's own rule and controls,
//! the rule tester and the review events.
//!
//! The connector rules (`/v1/policies/connectors`, `/v1/policies/chat-writes`) stay in [`crate::connectors`]. Each
//! path is named once here. The caller sends the call with its own transport and reads the answer as it always did.

use crate::url::segment;

/// `GET` and `PUT`: the organization's chat rule.
pub const ORGANIZATION: &str = "/v1/policies/organization";
/// `GET` and `PUT`: the organization's rule for Claude Code.
pub const CLAUDE: &str = "/v1/policies/agents/claude";
/// `GET` and `PUT`: the organization's rule for Codex.
pub const CODEX: &str = "/v1/policies/agents/codex";
/// The organization's controls: listed, set and ended.
pub const CONTROLS: &str = "/v1/policies/controls";
/// `POST`: try a rule on a sample.
pub const TEST: &str = "/v1/policies/test";
/// `GET`: the review events. `PUT`: set the review level.
pub const REVIEW_EVENTS: &str = "/v1/policies/review-events";

/// `GET` and `PUT`: one team's own rule.
pub fn team(slug: &str) -> String {
    format!("/v1/policies/teams/{}", segment(slug))
}

/// One team's controls: listed, set and ended.
pub fn team_controls(slug: &str) -> String {
    format!("/v1/policies/teams/{}/controls", segment(slug))
}

#[cfg(test)]
#[path = "policies_tests.rs"]
mod tests;
