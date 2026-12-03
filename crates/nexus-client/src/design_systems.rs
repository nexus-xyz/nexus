//! Gateway's design system routes.
//!
//! Each path is named once here. The caller sends the call with its own transport. The id is encoded with
//! [`segment`], as the design systems page always encoded it.

use crate::url::segment;

/// `GET`: the organization's design systems.
pub const LIST: &str = "/v1/design-systems";

/// `GET`: one design system, with its rules.
pub fn one(id: &str) -> String {
    format!("{LIST}/{}", segment(id))
}

/// `POST`: make one design system the organization's default.
pub fn make_default(id: &str) -> String {
    format!("{LIST}/{}/default", segment(id))
}

#[cfg(test)]
#[path = "design_systems_tests.rs"]
mod tests;
