//! Display the usage last reported by Grok's own interactive log.

use chrono::{Local, TimeZone};
use nexus_workbench::event::SessionAgent;
use nexus_workbench::plans::PlanUsage;

pub(crate) fn applies(agent: SessionAgent) -> bool {
    agent.coding() == Some(nexus_client::agent_entries::Agent::Grok)
}

pub(crate) struct Details {
    pub(crate) has_limit: bool,
    pub(crate) note: String,
}

/// Explain when the number was read, or how to load it if it is missing or expired.
pub(crate) fn details(plan: &PlanUsage, now: i64) -> Option<Details> {
    if !applies(plan.agent) || !plan.signed_in {
        return None;
    }
    let (has_limit, note) = match plan.limits.first() {
        None => (false, "Run `grok` in a terminal to load your Grok plan usage.".into()),
        Some(limit) if limit.resets_at.is_some_and(|at| at <= now) => (
            false,
            "Run `grok` in a terminal to load this week's Grok plan usage.".into(),
        ),
        Some(_) => (true, refresh_note(plan.fetched_at, now, &Local)),
    };
    Some(Details { has_limit, note })
}

fn refresh_note<Tz: TimeZone>(fetched_at: Option<i64>, now: i64, zone: &Tz) -> String
where
    Tz::Offset: std::fmt::Display,
{
    const REFRESH: &str = "Run `grok` to refresh.";
    let Some(at) = fetched_at.and_then(|at| zone.timestamp_millis_opt(at).single()) else {
        return REFRESH.into();
    };
    let day = if zone
        .timestamp_millis_opt(now)
        .single()
        .is_some_and(|today| today.date_naive() == at.date_naive())
    {
        "today".into()
    } else {
        at.format("%b %-d, %Y").to_string()
    };
    format!("As of {day} at {}. {REFRESH}", at.format("%H:%M"))
}

#[cfg(all(test, feature = "grok"))]
mod tests {
    use chrono::Utc;
    use nexus_workbench::plans::Limit;

    use super::*;

    #[test]
    fn popover_notes_cover_missing_current_and_expired_usage() {
        let mut plan = PlanUsage::signed_out(SessionAgent::Grok, None);
        // The caller handles a known signed-out login.
        assert!(details(&plan, 0).is_none());

        plan.signed_in = true;
        let missing = details(&plan, 0).unwrap();
        assert!(!missing.has_limit);
        assert_eq!(missing.note, "Run `grok` in a terminal to load your Grok plan usage.");

        plan.fetched_at = Some(0);
        plan.limits.push(Limit {
            models: vec![],
            label: "Weekly".into(),
            used_percent: 6.,
            resets_at: Some(600_000),
        });
        let current = details(&plan, 0).unwrap();
        assert!(current.has_limit);
        assert!(current.note.starts_with("As of today at "));
        assert!(current.note.ends_with("Run `grok` to refresh."));

        let expired = details(&plan, 600_000).unwrap();
        assert!(!expired.has_limit);
        assert_eq!(
            expired.note,
            "Run `grok` in a terminal to load this week's Grok plan usage."
        );
    }

    #[test]
    fn the_refresh_note_dates_yesterdays_reading() {
        assert_eq!(
            refresh_note(Some(0), 86_400_000, &Utc),
            "As of Jan 1, 1970 at 00:00. Run `grok` to refresh."
        );
    }
}
