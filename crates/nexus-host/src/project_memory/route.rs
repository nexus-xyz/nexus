//! What Gateway's answers mean for a cloud machine's project memory: which path a session's memory call takes.
//!
//! Only the state route (`GET /v1/projects/{id}/memory`) can send a session to today's path ([`State::Absent`],
//! [`State::Off`]). A note route's answer can deny or reset, never route a call to the legacy path.

/// The project's memory as the state route answered it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    /// Memory is on and this machine's session may read it.
    Synced,
    /// No memory route here: an older Gateway, or its flag is off. Today's path.
    Absent,
    /// The project's memory switch is off. Gateway keeps the notes. Today's path, after a purge of the cache.
    Off,
    /// This machine's session may no longer read the project's memory. Purge, then refuse.
    Denied,
    /// No answer that settles it. Refuse, retryably. Never today's path.
    Unknown,
}

impl State {
    /// Whether a session's call takes today's path (the notes' copy, the app and the machine's queue).
    pub(crate) fn legacy(self) -> bool {
        matches!(self, Self::Absent | Self::Off)
    }

    /// Whether the project's cached notes and operation texts go.
    pub(crate) fn purges(self) -> bool {
        matches!(self, Self::Off | Self::Denied)
    }
}

/// The error codes of a 404 that means "no such route", as Gateway answers an unknown path and as projects that are
/// off for the organization answer. A memory route answers `project_not_found` for a project this caller can't see.
const ABSENT_404: [&str; 1] = ["not_found"];

/// The state route's answer, from its status and its error code.
pub(crate) fn state(status: u16, code: Option<&str>) -> State {
    match (status, code) {
        (200, _) => State::Synced,
        (405, _) => State::Absent,
        (404, None) => State::Absent,
        (404, Some(code)) if ABSENT_404.contains(&code) => State::Absent,
        (409, Some("project_memory_off")) => State::Off,
        _ => denied(status, code).unwrap_or(State::Unknown),
    }
}

/// [`State::Denied`] when any memory route's answer says this session lost the project's memory.
pub(crate) fn denied(status: u16, code: Option<&str>) -> Option<State> {
    match (status, code) {
        (404, Some("project_not_found")) | (403, Some("memory_read_forbidden" | "memory_project_scope")) => {
            Some(State::Denied)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_route_or_an_off_switch_takes_todays_path() {
        // An older Gateway, or its flag off: the module route's 405 and the unknown path's 404.
        assert!(state(405, None).legacy());
        assert!(state(404, Some("not_found")).legacy());
        assert!(state(404, None).legacy());
        // The project's switch is off: today's path, and the cache goes.
        assert_eq!(state(409, Some("project_memory_off")), State::Off);
        assert!(State::Off.legacy() && State::Off.purges());

        // Lost access never falls back: the write would land somewhere the project can't see.
        for (status, code) in [
            (404, "project_not_found"),
            (403, "memory_read_forbidden"),
            (403, "memory_project_scope"),
        ] {
            let decided = state(status, Some(code));
            assert_eq!(decided, State::Denied, "{status} {code}");
            assert!(!decided.legacy() && decided.purges());
        }
        // Anything unexpected waits for a real answer.
        for (status, code) in [
            (500, None),
            (503, None),
            (401, None),
            (409, Some("other")),
            (404, Some("odd")),
        ] {
            assert_eq!(state(status, code), State::Unknown, "{status} {code:?}");
            assert!(!State::Unknown.legacy() && !State::Unknown.purges());
        }
        assert_eq!(state(200, None), State::Synced);
    }

    #[test]
    fn a_note_route_denies_but_never_routes_to_todays_path() {
        assert_eq!(denied(403, Some("memory_project_scope")), Some(State::Denied));
        assert_eq!(denied(404, Some("note_not_found")), None);
        assert_eq!(denied(405, None), None);
        assert_eq!(denied(409, Some("project_memory_off")), None);
    }
}
