//! Gateway's skill routes: a person's skills, the organization's library and the promotions between them.
//!
//! Each path is named once here. The caller sends the call with its own transport.

use crate::url::{enc, form};

/// `GET`: this person's skills. `POST`: save one (`content`).
pub const SKILLS: &str = "/v1/skills";
/// `GET`: the organization's skill library.
pub const LIBRARY: &str = "/v1/skill-library";
/// `GET`: skill promotions. The caller adds its own query, or use [`promotions`].
pub const PROMOTIONS: &str = "/v1/skill-promotions";

/// `GET`: one of this person's skills. The id is form-encoded, as the skills page always sent it.
pub fn skill(id: &str) -> String {
    format!("{SKILLS}/{}", form(id))
}

/// `GET`: one promotion.
pub fn promotion(id: &str) -> String {
    format!("{PROMOTIONS}/{}", enc(id))
}

/// `GET`: 50 promotions: only the person's own (`mine`), only those in `state` (anything but `all`), after `cursor`.
pub fn promotions(mine: bool, state: &str, cursor: Option<&str>) -> String {
    let mut path = format!("{PROMOTIONS}?limit=50");
    if mine {
        path.push_str("&mine=true");
    }
    if state != "all" {
        path.push_str(&format!("&state={}", enc(state)));
    }
    if let Some(cursor) = cursor {
        path.push_str(&format!("&cursor={}", enc(cursor)));
    }
    path
}

#[cfg(test)]
#[path = "skills_tests.rs"]
mod tests;
