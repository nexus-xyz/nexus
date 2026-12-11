//! The quiet line under the cloud start: who pays for a new cloud session and, while the organization runs on the free
//! start, what the free start covers for cloud.

use nexus_workbench::event::{SessionAgent, Via};

use super::new_code::who_pays::pay_note;
use crate::code_run::Payer;

/// The server owns the free start's cloud terms: this app only says them, and changing a value here does not change
/// what the server allows.
///
/// The free start runs this many cloud machines per organization at a time.
const FREE_START_MACHINES: usize = 1;
/// The server ends a run on the free start after this many hours.
const FREE_START_RUN_HOURS: usize = 2;
/// The free start offers no port links, so no preview links.
const FREE_START_PREVIEW_LINKS: bool = false;

/// Who pays for a new cloud session, and on the free start what it covers for cloud.
pub(super) fn line(via: Via, agent: SessionAgent, org: &str, free_start: bool) -> String {
    if via == Via::Nexus && free_start {
        return format!("Your organization runs on the free start: {}.", free_start_terms());
    }
    pay_note(Some(via), agent, Payer::Credits, "", org).unwrap_or_default()
}

/// The free start's cloud terms: "one cloud machine at a time, 2 h a run, and no preview links".
pub(super) fn free_start_terms() -> String {
    let machines = match FREE_START_MACHINES {
        1 => "one cloud machine".to_string(),
        count => format!("{count} cloud machines"),
    };
    let run = format!("{FREE_START_RUN_HOURS} h a run");
    let preview = if FREE_START_PREVIEW_LINKS {
        "preview links".to_string()
    } else {
        "no preview links".to_string()
    };
    format!("{machines} at a time, {run}, and {preview}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_free_start_line_says_who_pays_and_what_it_covers() {
        assert_eq!(
            line(Via::Nexus, SessionAgent::Claude, "Acme", true),
            "Your organization runs on the free start: one cloud machine at a time, 2 h a run, and no preview links."
        );
    }

    #[test]
    fn the_free_start_terms_are_the_servers() {
        assert_eq!(
            free_start_terms(),
            "one cloud machine at a time, 2 h a run, and no preview links"
        );
    }

    #[test]
    fn the_budget_line_counts_toward_the_organization() {
        assert_eq!(
            line(Via::Nexus, SessionAgent::Claude, "Acme", false),
            "Counts toward Acme's budget"
        );
        assert_eq!(
            line(Via::Nexus, SessionAgent::Claude, "", false),
            "Counts toward your organization's budget"
        );
    }

    #[test]
    fn the_plan_line_runs_with_the_persons_plan() {
        assert_eq!(
            line(Via::Subscription, SessionAgent::Claude, "Acme", false),
            "Runs with Claude Code"
        );
        // The free start pays Nexus calls, never the person's own plan.
        assert_eq!(
            line(Via::Subscription, SessionAgent::Claude, "Acme", true),
            "Runs with Claude Code"
        );
    }
}
