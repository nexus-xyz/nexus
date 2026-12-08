//! The personal settings an organization's admin locked, read from `GET /v1/orgs/settings`'s optional `personalLocks`.
//! An admin may lock six: single sign-on, name from a directory, local sessions, crash reports, API key expiry and
//! personal memory. A locked row in Settings names who locked it, and the person cannot change it. With personal memory
//! locked, nothing is saved and the reply says memory is off.
//!
//! The field, as a shell reads it (absent or not a list: nothing is locked):
//!
//! ```json
//! {"personalLocks": [{"setting": "personalMemory", "value": false, "lockedBy": {"userId": "u_ana", "name": "Ana Souza"}}]}
//! ```
//!
//! An entry with an unknown `setting`, or without `lockedBy.name`, is left out.

use serde_json::Value;

/// The body field that carries the locks.
pub const FIELD: &str = "personalLocks";

/// A personal setting an admin may lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockedSetting {
    SingleSignOn,
    DirectoryName,
    LocalSessions,
    CrashReports,
    ApiKeyExpiry,
    PersonalMemory,
}

impl LockedSetting {
    pub const ALL: [LockedSetting; 6] = [
        LockedSetting::SingleSignOn,
        LockedSetting::DirectoryName,
        LockedSetting::LocalSessions,
        LockedSetting::CrashReports,
        LockedSetting::ApiKeyExpiry,
        LockedSetting::PersonalMemory,
    ];

    /// The setting's id in `personalLocks`.
    pub fn key(self) -> &'static str {
        match self {
            LockedSetting::SingleSignOn => "singleSignOn",
            LockedSetting::DirectoryName => "directoryName",
            LockedSetting::LocalSessions => "localSessions",
            LockedSetting::CrashReports => "crashReports",
            LockedSetting::ApiKeyExpiry => "apiKeyExpiry",
            LockedSetting::PersonalMemory => "personalMemory",
        }
    }

    pub fn parse(key: &str) -> Option<LockedSetting> {
        LockedSetting::ALL.into_iter().find(|setting| setting.key() == key)
    }
}

/// One lock: the setting, who locked it and the value it holds, when Gateway sends one.
#[derive(Debug, Clone, PartialEq)]
pub struct OrgLock {
    pub setting: LockedSetting,
    /// The admin's name, as Gateway sends it.
    pub by: String,
    pub value: Option<Value>,
}

impl OrgLock {
    /// The few words beside the row: "Locked by Ana Souza".
    pub fn reason(&self) -> String {
        format!("Locked by {}", self.by)
    }

    /// The value the row shows: the lock's, when it is a switch's, else the person's own.
    pub fn switch(&self, own: bool) -> bool {
        self.value.as_ref().and_then(Value::as_bool).unwrap_or(own)
    }
}

/// Every lock of one organization.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OrgLocks(Vec<OrgLock>);

impl OrgLocks {
    pub fn get(&self, setting: LockedSetting) -> Option<&OrgLock> {
        self.0.iter().find(|lock| lock.setting == setting)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The locks in an organization settings body. None of them when the field is absent, which is today's Gateway.
pub fn org_locks_of(body: &Value) -> OrgLocks {
    let Some(entries) = body.get(FIELD).and_then(Value::as_array) else {
        return OrgLocks::default();
    };
    let mut locks: Vec<OrgLock> = Vec::new();
    for entry in entries {
        let Some(setting) = entry
            .get("setting")
            .and_then(Value::as_str)
            .and_then(LockedSetting::parse)
        else {
            continue;
        };
        let Some(by) = entry
            .pointer("/lockedBy/name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
        else {
            continue;
        };
        if locks.iter().any(|lock| lock.setting == setting) {
            continue;
        }
        locks.push(OrgLock {
            setting,
            by: by.to_string(),
            value: entry.get("value").cloned().filter(|value| !value.is_null()),
        });
    }
    OrgLocks(locks)
}

/// What "Remember that…" and Add a note answer while personal memory is locked: "Memory is off in Acme. Ana Souza
/// locked it."
pub fn memory_off_text(org_name: &str, lock: &OrgLock) -> String {
    let org = org_name.trim();
    let org = if org.is_empty() { "your organization" } else { org };
    format!("Memory is off in {org}. {} locked it.", lock.by)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn acme() -> Value {
        json!({"chatRetentionDays": 90, "personalLocks": [
            {"setting": "personalMemory", "value": false, "lockedBy": {"userId": "u_ana", "name": "Ana Souza"}},
            {"setting": "crashReports", "value": true, "lockedBy": {"name": "Dev Patel"}},
            {"setting": "apiKeyExpiry", "value": 90, "lockedBy": {"name": "Ana Souza"}},
            {"setting": "screenColor", "value": "red", "lockedBy": {"name": "Ana Souza"}},
            {"setting": "localSessions", "value": false},
            {"setting": "personalMemory", "value": true, "lockedBy": {"name": "Someone Else"}},
        ]})
    }

    #[test]
    fn todays_body_locks_nothing() {
        assert!(org_locks_of(&json!({"chatRetentionDays": 90})).is_empty());
        assert!(org_locks_of(&json!({"personalLocks": {"personalMemory": true}})).is_empty());
    }

    #[test]
    fn known_settings_with_a_name_are_read_once() {
        let locks = org_locks_of(&acme());
        let memory = locks.get(LockedSetting::PersonalMemory).expect("memory is locked");
        assert_eq!(memory.by, "Ana Souza");
        assert_eq!(memory.reason(), "Locked by Ana Souza");
        assert_eq!(memory.value, Some(json!(false)));
        assert_eq!(
            locks.get(LockedSetting::CrashReports).map(|lock| lock.by.as_str()),
            Some("Dev Patel")
        );
        // No name: left out, and the switch stays the person's.
        assert!(locks.get(LockedSetting::LocalSessions).is_none());
        assert!(locks.get(LockedSetting::SingleSignOn).is_none());
    }

    #[test]
    fn a_switch_shows_the_locked_value() {
        let locks = org_locks_of(&acme());
        assert!(!locks.get(LockedSetting::PersonalMemory).unwrap().switch(true));
        assert!(locks.get(LockedSetting::CrashReports).unwrap().switch(false));
        // Not a switch's value: the person's own shows.
        assert!(locks.get(LockedSetting::ApiKeyExpiry).unwrap().switch(true));
    }

    #[test]
    fn every_setting_round_trips_its_key() {
        for setting in LockedSetting::ALL {
            assert_eq!(LockedSetting::parse(setting.key()), Some(setting));
        }
        assert_eq!(LockedSetting::parse("memory"), None);
    }

    #[test]
    fn memory_off_names_the_org_and_who_locked_it() {
        let locks = org_locks_of(&acme());
        let lock = locks.get(LockedSetting::PersonalMemory).unwrap();
        assert_eq!(
            memory_off_text("Acme", lock),
            "Memory is off in Acme. Ana Souza locked it."
        );
        assert_eq!(
            memory_off_text(" ", lock),
            "Memory is off in your organization. Ana Souza locked it."
        );
    }
}
