//! Display the usage last reported by Grok's own interactive log.

use chrono::{Local, TimeZone};
use nexus_workbench::event::SessionAgent;
use nexus_workbench::plans::PlanUsage;

/// Whether this agent uses Grok's interactive log for its plan usage.
pub(crate) fn applies(agent: SessionAgent) -> bool {
    agent.coding() == Some(nexus_client::agent_entries::Agent::Grok)
}

/// The usage note and whether the reading can show a limit.
pub(crate) struct Details {
    /// Whether the log reported a supported limit whose window is still open.
    pub(crate) has_limit: bool,
    /// When the number was fetched, or how to check usage. Empty for a current ACP reading.
    pub(crate) note: String,
}

/// Explain when Grok fetched the number or how to check usage when it cannot be shown.
pub(crate) fn details(plan: &PlanUsage, now: i64) -> Option<Details> {
    if !applies(plan.agent) || !plan.signed_in {
        return None;
    }
    let (has_limit, note) = match plan.limits.first() {
        None if plan.fetched_at.is_some() => {
            let help = super::ui(plan.agent).plan_usage_help().unwrap_or_default();
            (false, format!("Nexus can't read this Grok plan's usage yet. {help}"))
        }
        None => (false, "Run `grok` in a terminal to load your Grok plan usage.".into()),
        Some(limit) if limit.resets_at.is_some_and(|at| at <= now) => (
            false,
            if plan.log_checked_at.is_some() {
                "Run `grok` in a terminal to load this week's Grok plan usage.".into()
            } else {
                "A Grok limit just reset. Reading it again…".into()
            },
        ),
        Some(_)
            if plan.log_checked_at.is_some() || plan.fetched_at.is_some_and(|at| now.saturating_sub(at) > 600_000) =>
        {
            (
                true,
                refresh_note(plan.fetched_at, now, &Local, plan.log_checked_at.is_some()),
            )
        }
        Some(_) => (true, String::new()),
    };
    Some(Details { has_limit, note })
}

fn refresh_note<Tz: TimeZone>(fetched_at: Option<i64>, now: i64, zone: &Tz, from_log: bool) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let refresh = if from_log { " Run `grok` to refresh." } else { "" };
    let Some(at) = fetched_at.and_then(|at| zone.timestamp_millis_opt(at).single()) else {
        return refresh.trim_start().into();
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
    format!(
        "As of {day} at {}.{refresh}",
        nexus_workbench::limit_stop::plan_time(&at)
    )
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
        let unsupported = details(&plan, 0).unwrap();
        assert!(!unsupported.has_limit);
        assert_eq!(
            unsupported.note,
            "Nexus can't read this Grok plan's usage yet. Run `grok` in a terminal, then type `/usage` to see it."
        );

        plan.limits.push(Limit {
            models: vec![],
            label: "Weekly".into(),
            used_percent: 6.,
            resets_at: Some(600_000),
        });
        assert_eq!(details(&plan, 0).unwrap().note, "");
        assert_eq!(
            details(&plan, 600_000).unwrap().note,
            "A Grok limit just reset. Reading it again…"
        );
        plan.log_checked_at = plan.fetched_at;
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
    fn a_live_reading_shows_its_age_only_after_ten_minutes() {
        let plan = PlanUsage {
            signed_in: true,
            fetched_at: Some(0),
            limits: vec![Limit {
                models: vec![],
                label: "Weekly".into(),
                used_percent: 9.,
                resets_at: Some(2_000_000),
            }],
            ..PlanUsage::signed_out(SessionAgent::Grok, None)
        };
        assert!(details(&plan, 600_000).unwrap().note.is_empty());
        let note = details(&plan, 600_001).unwrap().note;
        assert!(note.starts_with("As of "));
        assert!(!note.contains("Run"));
    }

    #[test]
    fn the_refresh_note_dates_yesterdays_reading() {
        assert_eq!(
            refresh_note(Some(0), 86_400_000, &Utc, true),
            "As of Jan 1, 1970 at 12:00 AM. Run `grok` to refresh."
        );
    }
}
