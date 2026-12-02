//! Gateway's routes for the coding agents a person runs through Nexus: which agents the person may use, and the
//! agent sessions the organization has run.
//!
//! Not [`crate::agents`], which is how `nexus claude` and `nexus codex` launch. Each path is named once here. The
//! caller sends the call with its own transport and reads the answer as it always did.

/// `GET` and `PUT`: which coding agents the organization lets this person use.
pub const ACCESS: &str = "/v1/agents/access";
/// `GET`: the agent sessions the organization has run, newest first.
pub const SESSIONS: &str = "/v1/agents/sessions";

#[cfg(test)]
#[path = "agent_routes_tests.rs"]
mod tests;
