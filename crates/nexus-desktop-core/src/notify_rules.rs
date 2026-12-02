//! Which notifications this computer shows, by what they are about (Settings › Notifications): the person's switches
//! per moment, a pause, muted sessions and the organization's groups. `settings.json` keeps them under
//! `notificationRules`; [`allowed`], [`assistant_allowed`] and [`organization_allowed`] decide each notification.
//! The shell still stays quiet on the session the person is looking at ([`crate::notify::wanted`]).

use serde::{Deserialize, Serialize};

use crate::settings::Settings;

/// The most muted sessions kept: muting one more lets the oldest go.
pub const MAX_MUTED: usize = 50;
/// A pause with no end: until the person resumes.
pub const UNTIL_RESUMED: i64 = i64::MAX;

/// What a session's notification is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    /// An approval, a question, a secret request or browser control: the session waits for the person.
    NeedsYou,
    /// A turn ended.
    Finished,
    /// A turn stopped with an error, or a hook failed.
    Error,
    /// A check failed, a review asked for changes or a conflict appeared. `taken`: the agent was sent it.
    PullRequest { taken: bool },
}

/// Which pull request changes notify.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PullLevel {
    /// Only the changes the agent was not sent.
    #[default]
    Untaken,
    /// Every change, also the ones the agent was sent.
    Every,
    Off,
}

/// A session muted from its notification: only its needs-you moments still notify.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Muted {
    pub id: String,
    pub title: String,
    /// When it was muted, in Unix milliseconds.
    pub at: i64,
}

/// The person's notification rules for this computer. Every switch is on when unset.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotifyRules {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs_you: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errors: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_requests: Option<PullLevel>,
    /// Sessions on the person's servers (`machines.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub servers: Option<bool>,
    /// The Assistant's. Unset, it follows "Sessions", as before it had its own switch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assistant: Option<bool>,
    /// Quiet until this time, in Unix milliseconds ([`UNTIL_RESUMED`]: until the person resumes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused_until: Option<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub muted: Vec<Muted>,
    /// The organization's groups this computer does not show (`usage_and_billing`, …).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub organization_off: Vec<String>,
}

impl NotifyRules {
    pub fn is_default(&self) -> bool {
        *self == NotifyRules::default()
    }

    /// Whether the switch for `moment` is on.
    pub fn moment_on(&self, moment: Moment) -> bool {
        match moment {
            Moment::NeedsYou => self.needs_you.unwrap_or(true),
            Moment::Finished => self.finished.unwrap_or(true),
            Moment::Error => self.errors.unwrap_or(true),
            Moment::PullRequest { taken } => match self.pull_level() {
                PullLevel::Off => false,
                PullLevel::Every => true,
                PullLevel::Untaken => !taken,
            },
        }
    }

    pub fn pull_level(&self) -> PullLevel {
        self.pull_requests.unwrap_or_default()
    }

    pub fn servers_on(&self) -> bool {
        self.servers.unwrap_or(true)
    }

    /// Whether a pause holds at `now` (Unix milliseconds).
    pub fn paused(&self, now: i64) -> bool {
        self.paused_until.is_some_and(|until| until > now)
    }

    pub fn is_muted(&self, thread_id: &str) -> bool {
        self.muted.iter().any(|muted| muted.id == thread_id)
    }

    /// Mutes `id`, newest first; the oldest past [`MAX_MUTED`] is let go. Muting it again moves it to the top.
    pub fn mute(&mut self, id: &str, title: &str, at: i64) {
        self.unmute(id);
        self.muted.insert(
            0,
            Muted {
                id: id.to_string(),
                title: title.to_string(),
                at,
            },
        );
        self.muted.truncate(MAX_MUTED);
    }

    pub fn unmute(&mut self, id: &str) {
        self.muted.retain(|muted| muted.id != id);
    }
}

/// Whether "Sessions" is on: `sessionNotifications`, on by default.
pub fn sessions_on(settings: &Settings) -> bool {
    settings.session_notifications.unwrap_or(true)
}

/// Whether a session's `moment` notifies: "Sessions" and the moment's switch are on, no pause holds, and the session
/// is not muted (a muted one still asks for the person). `remote`: it runs on one of the person's servers.
pub fn allowed(settings: &Settings, moment: Moment, remote: bool, thread_id: &str, now: i64) -> bool {
    let rules = &settings.notification_rules;
    sessions_on(settings)
        && !rules.paused(now)
        && (!remote || rules.servers_on())
        && (moment == Moment::NeedsYou || !rules.is_muted(thread_id))
        && rules.moment_on(moment)
}

/// Whether the Assistant's switch is on. Unset, it is "Sessions"' value.
pub fn assistant_on(settings: &Settings) -> bool {
    settings
        .notification_rules
        .assistant
        .unwrap_or_else(|| sessions_on(settings))
}

/// Whether the Assistant's notification shows: its switch is on and no pause holds.
pub fn assistant_allowed(settings: &Settings, now: i64) -> bool {
    assistant_on(settings) && !settings.notification_rules.paused(now)
}

/// Whether this computer shows the organization's `group`. `pathNotifications` off (the switch before groups) turns
/// every group off.
pub fn organization_on(settings: &Settings, group: &str) -> bool {
    settings.path_notifications != Some(false)
        && !settings
            .notification_rules
            .organization_off
            .iter()
            .any(|off| off == group)
}

/// Turns the organization's `group` on or off on this computer. From the old all-groups switch off, the other
/// `groups` stay off.
pub fn set_organization(settings: &mut Settings, groups: &[&str], group: &str, on: bool) {
    if settings.path_notifications == Some(false) {
        settings.path_notifications = None;
        settings.notification_rules.organization_off = groups.iter().map(|group| group.to_string()).collect();
    }
    let off = &mut settings.notification_rules.organization_off;
    off.retain(|other| other != group);
    if !on {
        off.push(group.to_string());
    }
}

/// Whether an organization notification shows: its group is on (a notice with no known group shows) and no pause
/// holds.
pub fn organization_allowed(settings: &Settings, group: Option<&str>, now: i64) -> bool {
    !settings.notification_rules.paused(now) && group.is_none_or(|group| organization_on(settings, group))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_000_000;

    fn with(change: impl FnOnce(&mut NotifyRules)) -> Settings {
        let mut settings = Settings::default();
        change(&mut settings.notification_rules);
        settings
    }

    #[test]
    fn every_moment_notifies_by_default() {
        let settings = Settings::default();
        for moment in [
            Moment::NeedsYou,
            Moment::Finished,
            Moment::Error,
            Moment::PullRequest { taken: false },
        ] {
            assert!(allowed(&settings, moment, false, "t", NOW), "{moment:?}");
            assert!(allowed(&settings, moment, true, "t", NOW), "{moment:?} on a server");
        }
        assert!(
            !allowed(&settings, Moment::PullRequest { taken: true }, false, "t", NOW),
            "the agent has it"
        );
        assert!(assistant_allowed(&settings, NOW));
        assert!(organization_allowed(&settings, Some("usage_and_billing"), NOW));
    }

    #[test]
    fn each_switch_mutes_only_its_moment() {
        let settings = with(|rules| rules.finished = Some(false));
        assert!(!allowed(&settings, Moment::Finished, false, "t", NOW));
        assert!(allowed(&settings, Moment::Error, false, "t", NOW));
        let settings = with(|rules| rules.servers = Some(false));
        assert!(!allowed(&settings, Moment::NeedsYou, true, "t", NOW));
        assert!(allowed(&settings, Moment::NeedsYou, false, "t", NOW));
        let settings = with(|rules| rules.pull_requests = Some(PullLevel::Every));
        assert!(allowed(&settings, Moment::PullRequest { taken: true }, false, "t", NOW));
        let settings = with(|rules| rules.pull_requests = Some(PullLevel::Off));
        assert!(!allowed(
            &settings,
            Moment::PullRequest { taken: false },
            false,
            "t",
            NOW
        ));
        let settings = Settings {
            session_notifications: Some(false),
            ..Default::default()
        };
        assert!(!allowed(&settings, Moment::NeedsYou, false, "t", NOW), "Sessions off");
    }

    #[test]
    fn a_pause_holds_everything_until_it_ends() {
        let settings = with(|rules| rules.paused_until = Some(NOW + 1));
        assert!(!allowed(&settings, Moment::NeedsYou, false, "t", NOW));
        assert!(!assistant_allowed(&settings, NOW));
        assert!(!organization_allowed(&settings, None, NOW));
        assert!(allowed(&settings, Moment::NeedsYou, false, "t", NOW + 1), "it ended");
        let settings = with(|rules| rules.paused_until = Some(UNTIL_RESUMED));
        assert!(settings.notification_rules.paused(i64::MAX - 1));
    }

    #[test]
    fn a_muted_session_still_asks_for_the_person() {
        let mut settings = Settings::default();
        settings.notification_rules.mute("t", "Fix the tests", NOW);
        assert!(allowed(&settings, Moment::NeedsYou, false, "t", NOW));
        assert!(!allowed(&settings, Moment::Finished, false, "t", NOW));
        assert!(allowed(&settings, Moment::Finished, false, "other", NOW));
        settings.notification_rules.unmute("t");
        assert!(allowed(&settings, Moment::Finished, false, "t", NOW));
    }

    #[test]
    fn muting_keeps_the_newest_first_and_at_most_max_muted() {
        let mut rules = NotifyRules::default();
        for n in 0..=MAX_MUTED {
            rules.mute(&format!("t{n}"), "x", n as i64);
        }
        assert_eq!(rules.muted.len(), MAX_MUTED);
        assert_eq!(rules.muted[0].id, format!("t{MAX_MUTED}"));
        assert!(!rules.is_muted("t0"), "the oldest was let go");
        rules.mute("t1", "again", 99);
        assert_eq!((rules.muted[0].id.as_str(), rules.muted.len()), ("t1", MAX_MUTED));
    }

    #[test]
    fn the_assistant_follows_sessions_until_it_has_its_own_value() {
        let mut settings = Settings {
            session_notifications: Some(false),
            ..Default::default()
        };
        assert!(!assistant_on(&settings));
        settings.notification_rules.assistant = Some(true);
        assert!(assistant_on(&settings));
    }

    #[test]
    fn the_organization_turns_off_by_group_and_the_old_switch_carries_over() {
        let groups = ["usage_and_billing", "account_and_security"];
        let mut settings = Settings::default();
        set_organization(&mut settings, &groups, "usage_and_billing", false);
        assert!(!organization_allowed(&settings, Some("usage_and_billing"), NOW));
        assert!(organization_allowed(&settings, Some("account_and_security"), NOW));
        assert!(organization_allowed(&settings, None, NOW), "a notice of no known group");
        set_organization(&mut settings, &groups, "usage_and_billing", true);
        assert!(settings.notification_rules.organization_off.is_empty());
        // The old switch was off: every group was off, so turning one on leaves the others off.
        let mut settings = Settings {
            path_notifications: Some(false),
            ..Default::default()
        };
        assert!(!organization_on(&settings, "account_and_security"));
        set_organization(&mut settings, &groups, "account_and_security", true);
        assert_eq!(settings.path_notifications, None);
        assert!(organization_on(&settings, "account_and_security"));
        assert!(!organization_on(&settings, "usage_and_billing"));
    }

    #[test]
    fn the_rules_round_trip_in_camel_case_and_are_left_out_when_default() {
        let settings = with(|rules| {
            rules.pull_requests = Some(PullLevel::Every);
            rules.paused_until = Some(5);
        });
        let json = serde_json::to_value(&settings).expect("serializes");
        assert_eq!(
            json["notificationRules"],
            serde_json::json!({ "pullRequests": "every", "pausedUntil": 5 })
        );
        let back: Settings = serde_json::from_value(json).expect("reads back");
        assert_eq!(back, settings);
        let json = serde_json::to_value(Settings::default()).expect("serializes");
        assert!(json.get("notificationRules").is_none());
    }
}
