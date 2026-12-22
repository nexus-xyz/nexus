//! What an administrator decides for Nexus on this computer (README.md, "Managed configuration"), from three places,
//! merged into one [`Policy`]:
//!
//! - **macOS managed preferences**, domain `xyz.nexus.mac` (a configuration profile from Jamf, Kandji or Intune; the
//!   sample is `xyz.nexus.mac.mobileconfig`), read through CFPreferences, which layers a profile's forced values over
//!   the person's own (`defaults write xyz.nexus.mac …`). The keys are the ones the retired Swift app read.
//! - **Windows Group Policy**, `HKLM\Software\Policies\Nexus` (then `HKCU\…`), the same keys as registry values
//!   (`REG_SZ` for text, `REG_DWORD` 0/1 for switches). Every value there is forced: only administrators write it.
//! - **The managed JSON file** every native client reads (`nexus_client::config::ManagedConfig`): `url`, `org`,
//!   `uiUrl`, `lockUrl`, and the limits `maxPermissionMode`
//!   and `allowedAgents` (`nexus_workbench::org_limits`).
//!
//! For the Gateway, Nexus UI and the organization, a forced preference wins, then the JSON file, then a preference the
//! person set. Switches apply whoever set them; a forced one is shown as managed and cannot be changed in the app.
//! No secret is ever read from any of them: people sign in as themselves.

use nexus_client::config::ManagedConfig;
use nexus_workbench::event::PermissionMode;
use nexus_workbench::org_limits::{AllowedAgents, OrgLimits};
use serde::Serialize;

/// The macOS preference domain (the Swift app's bundle identifier, kept so existing profiles keep working).
pub const MAC_DOMAIN: &str = "xyz.nexus.mac";
/// The Windows policy key, under HKLM (then HKCU).
pub const WINDOWS_KEY: &str = r"Software\Policies\Nexus";

/// The keys, as configuration profiles and Group Policy name them.
pub mod key {
    /// Text: the organization's Nexus Gateway. Forced, people cannot change it.
    pub const GATEWAY_URL: &str = "GatewayURL";
    /// Text: Nexus UI's base (`https://…/app`), for "Open in Nexus UI".
    pub const NEXUS_UI_URL: &str = "NexusUIURL";
    /// Text: the organization (slug or id) the app opens; after sign-in the app switches to it.
    pub const ORGANIZATION: &str = "Organization";
    /// Switch (default on): whether people may switch to another organization.
    pub const ALLOW_ORGANIZATION_SWITCHING: &str = "AllowOrganizationSwitching";
    /// Switch (default on): keep the local cache on disk; off, nothing but the keychain entry is stored.
    pub const ALLOW_LOCAL_CACHE: &str = "AllowLocalCache";
    /// Switch (default on): the global shortcut that opens the panel.
    pub const GLOBAL_SHORTCUT_ENABLED: &str = "GlobalShortcutEnabled";
    /// Switch: open at login. Forced, the app sets it at launch and the setting is locked.
    pub const LAUNCH_AT_LOGIN: &str = "LaunchAtLogin";
    /// Switch (default on): screen recordings for agents (macOS, crates/nexus-desktop-record). The person starts every recording and
    /// it stays on the computer; off, there is no shortcut, menu item or button for it.
    pub const SCREEN_CAPTURE_ENABLED: &str = "ScreenCaptureEnabled";
    /// Switch (default on): the hooks people set in Settings › Hooks (a command run on a Code session event). Off, none
    /// runs. A policy never adds a hook.
    pub const HOOKS_ENABLED: &str = "HooksEnabled";

    /// Text (a mode's id: `plan`, `default`, `acceptEdits`, `auto`, `bypassPermissions`): the highest permission mode a
    /// Code session may run in. Unset, there is no limit. The managed JSON file sets it too (`maxPermissionMode`), and
    /// the lower of the two holds.
    pub const MAX_PERMISSION_MODE: &str = nexus_workbench::org_limits::MAX_PERMISSION_MODE;

    /// Text (agent ids with commas between them: `claude`, `codex`, `nexus`, `antigravity`, `opencode`, `grok`, and `acp`
    /// for a person's own ACP agents): the agents that may run. Unset, every agent may. The managed JSON file sets it
    /// too (`allowedAgents`, a list), and only an agent in both may run.
    pub const ALLOWED_AGENTS: &str = nexus_workbench::org_limits::ALLOWED_AGENTS;

    pub const ALL: [&str; 11] = [
        GATEWAY_URL,
        NEXUS_UI_URL,
        ORGANIZATION,
        ALLOW_ORGANIZATION_SWITCHING,
        ALLOW_LOCAL_CACHE,
        GLOBAL_SHORTCUT_ENABLED,
        LAUNCH_AT_LOGIN,
        SCREEN_CAPTURE_ENABLED,
        HOOKS_ENABLED,
        MAX_PERMISSION_MODE,
        ALLOWED_AGENTS,
    ];
}

/// One preference's value, as a property list or the registry holds it.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    Bool(bool),
    Number(i64),
}

/// Where preferences come from: the OS (macOS, Windows), or a map in tests.
pub trait Source {
    fn value(&self, key: &str) -> Option<Value>;
    /// True when an administrator set the key (a configuration profile, Group Policy): people cannot change it.
    fn is_forced(&self, key: &str) -> bool;
    /// Where these come from, for the settings screen and support.
    fn describe(&self) -> String;
}

/// The merged decision, for the core and (serialised) for the webview's settings.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Policy {
    /// The Gateway, Nexus UI and organization, merged with the JSON file.
    #[serde(skip)]
    pub managed: Option<ManagedConfig>,
    pub organization: Option<String>,
    pub allow_organization_switching: bool,
    pub allow_local_cache: bool,
    pub global_shortcut_enabled: bool,
    /// Set by an administrator: the app applies it at launch.
    pub launch_at_login: Option<bool>,
    pub screen_capture_enabled: bool,
    pub hooks_enabled: bool,
    /// The highest permission mode a Code session may run in. None: no limit.
    pub max_permission_mode: Option<PermissionMode>,
    /// The agents that may run. None: every agent.
    pub allowed_agents: Option<AllowedAgents>,
    /// The keys an administrator forced (shown as "Managed by your organization").
    pub forced: Vec<String>,
    /// Where the preferences were read (domain, registry key), and the JSON file's path.
    pub sources: Vec<String>,
    /// Forced values the app could not read, one line each. Each takes its restrictive value: a switch is off, the
    /// highest permission mode is Plan only, and no agent may run.
    pub errors: Vec<String>,
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            managed: None,
            organization: None,
            allow_organization_switching: true,
            allow_local_cache: true,
            global_shortcut_enabled: true,
            launch_at_login: None,
            screen_capture_enabled: true,
            hooks_enabled: true,
            max_permission_mode: None,
            allowed_agents: None,
            forced: Vec::new(),
            sources: Vec::new(),
            errors: Vec::new(),
        }
    }
}

fn text(source: &dyn Source, key: &str) -> Option<String> {
    match source.value(key)? {
        Value::Text(text) => Some(text.trim().to_string()).filter(|text| !text.is_empty()),
        _ => None,
    }
}

fn switch(source: &dyn Source, key: &str) -> Option<bool> {
    match source.value(key)? {
        Value::Bool(value) => Some(value),
        Value::Number(value) => Some(value != 0),
        Value::Text(text) => match text.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" | "enabled" => Some(true),
            "0" | "false" | "no" | "off" | "disabled" => Some(false),
            _ => None,
        },
    }
}

/// A switch as the policy applies it: its value, else `None` when nobody set it. A forced value the app cannot read is
/// off and is recorded in `errors`: the administrator set something, and off is the restrictive reading.
fn forced_switch(source: &dyn Source, key: &str, errors: &mut Vec<String>) -> Option<bool> {
    let value = switch(source, key);
    if value.is_none() && source.is_forced(key) && source.value(key).is_some() {
        errors.push(format!(
            "{key}: the value your organization set is not on or off, so it is applied as off"
        ));
        return Some(false);
    }
    value
}

/// `MaxPermissionMode`, when it is set. A forced value that names no mode is Plan only and is recorded in `errors`.
fn forced_mode(source: &dyn Source, errors: &mut Vec<String>) -> Option<PermissionMode> {
    let text = match source.value(key::MAX_PERMISSION_MODE)? {
        Value::Text(text) => text,
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
    };
    match OrgLimits::from_mode(&text) {
        Ok(limits) => limits.max_mode,
        Err(why) if source.is_forced(key::MAX_PERMISSION_MODE) => {
            errors.push(why);
            OrgLimits::STRICTEST.max_mode
        }
        Err(_) => None,
    }
}

/// `AllowedAgents`, when it is set. A forced value that names no agent allows none.
fn forced_agents(source: &dyn Source, errors: &mut Vec<String>) -> Option<AllowedAgents> {
    let text = match source.value(key::ALLOWED_AGENTS)? {
        Value::Text(text) => text,
        Value::Bool(_) | Value::Number(_) => String::new(),
    };
    let (limits, error) = OrgLimits::from_agents(text.split(','));
    if source.is_forced(key::ALLOWED_AGENTS) {
        errors.extend(error);
        return limits.agents;
    }
    limits.agents.filter(|agents| *agents != AllowedAgents::NONE)
}

fn url(text: String) -> Option<String> {
    let text = text.trim_end_matches('/').to_string();
    if text.starts_with("https://") || text.starts_with("http://") {
        Some(text)
    } else if !text.contains("://") && text.contains('.') {
        Some(format!("https://{text}"))
    } else {
        None
    }
}

impl Policy {
    /// Merge the OS preferences (`source`) with the JSON file (`file`, at `file_path`).
    pub fn merge(source: &dyn Source, file: Option<ManagedConfig>, file_path: &str) -> Policy {
        let forced = |key: &str| source.is_forced(key);
        let mut managed = file.clone().unwrap_or_default();
        let pick = |key: &str, from_file: Option<String>, is_url: bool| -> Option<String> {
            let value = text(source, key).and_then(|value| if is_url { url(value) } else { Some(value) });
            match value {
                Some(value) if forced(key) => Some(value),
                value => from_file.or(value),
            }
        };
        managed.url = pick(key::GATEWAY_URL, managed.url.clone(), true);
        managed.ui_url = pick(key::NEXUS_UI_URL, managed.ui_url.clone(), true);
        managed.org = pick(key::ORGANIZATION, managed.org.clone(), false);
        managed.lock_url = managed.lock_url || (forced(key::GATEWAY_URL) && text(source, key::GATEWAY_URL).is_some());
        let any = managed.url.is_some() || managed.ui_url.is_some() || managed.org.is_some() || file.is_some();
        let mut sources = vec![source.describe()];
        if file.is_some() {
            sources.push(file_path.to_string());
        }
        let mut errors = Vec::new();
        // Each of these switches is on by default: unset, or set by the person to text the app cannot read.
        let mut on_unless_off = |key: &str| forced_switch(source, key, &mut errors) != Some(false);
        let allow_organization_switching = on_unless_off(key::ALLOW_ORGANIZATION_SWITCHING);
        let allow_local_cache = on_unless_off(key::ALLOW_LOCAL_CACHE);
        let global_shortcut_enabled = on_unless_off(key::GLOBAL_SHORTCUT_ENABLED);
        let screen_capture_enabled = on_unless_off(key::SCREEN_CAPTURE_ENABLED);
        let hooks_enabled = on_unless_off(key::HOOKS_ENABLED);
        let launch_at_login =
            forced_switch(source, key::LAUNCH_AT_LOGIN, &mut errors).filter(|_| forced(key::LAUNCH_AT_LOGIN));
        let max_permission_mode = forced_mode(source, &mut errors);
        let allowed_agents = forced_agents(source, &mut errors);
        Policy {
            organization: managed.org.clone(),
            managed: any.then_some(managed),
            allow_organization_switching,
            allow_local_cache,
            global_shortcut_enabled,
            launch_at_login,
            screen_capture_enabled,
            hooks_enabled,
            max_permission_mode,
            allowed_agents,
            forced: key::ALL
                .iter()
                .filter(|key| forced(key) && source.value(key).is_some())
                .map(|key| key.to_string())
                .collect(),
            sources,
            errors,
        }
    }

    /// Adds the managed JSON files' limits ([`OrgLimits::from_managed_files`]): the lower one holds.
    pub fn with_limits(mut self, (limits, errors): (OrgLimits, Vec<String>)) -> Policy {
        for (key, set) in [
            (key::MAX_PERMISSION_MODE, limits.max_mode.is_some()),
            (key::ALLOWED_AGENTS, limits.agents.is_some()),
        ] {
            if set && !self.is_forced(key) {
                self.forced.push(key.to_string());
            }
        }
        let limits = self.org_limits().and(limits);
        self.max_permission_mode = limits.max_mode;
        self.allowed_agents = limits.agents;
        self.errors.extend(errors);
        self
    }

    /// What the policy lets agents do, for the workbench.
    pub fn org_limits(&self) -> OrgLimits {
        OrgLimits {
            max_mode: self.max_permission_mode,
            agents: self.allowed_agents,
        }
    }

    /// Whether the person may move to `org` (its id and slug): always when switching is allowed; otherwise only the
    /// pinned organization.
    pub fn may_switch_to(&self, id: &str, slug: Option<&str>) -> bool {
        if self.allow_organization_switching {
            return true;
        }
        self.organization
            .as_deref()
            .is_some_and(|pinned| pinned == id || slug == Some(pinned))
    }

    pub fn is_forced(&self, key: &str) -> bool {
        self.forced.iter().any(|forced| forced == key)
    }
}

/// This computer's preferences: CFPreferences on macOS, the policy registry key on Windows, none elsewhere.
pub fn system() -> Box<dyn Source> {
    #[cfg(target_os = "macos")]
    {
        Box::new(mac::Preferences::new(MAC_DOMAIN))
    }
    #[cfg(windows)]
    {
        Box::new(registry::Registry)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        Box::new(None_)
    }
}

/// No OS preferences (Linux: the JSON file is the managed config).
#[allow(dead_code)]
struct None_;

impl Source for None_ {
    fn value(&self, _key: &str) -> Option<Value> {
        None
    }
    fn is_forced(&self, _key: &str) -> bool {
        false
    }
    fn describe(&self) -> String {
        "no OS preferences on this platform".into()
    }
}

#[cfg(target_os = "macos")]
mod mac {
    //! CFPreferences: `CFPreferencesCopyAppValue` returns the value from the highest layer that has it (a forced
    //! managed value, then the person's, then any-host and global ones); `CFPreferencesAppValueIsForced` says whether a
    //! configuration profile forces it. The only unsafe code in the app: two FFI calls with owned CoreFoundation
    //! strings, the returned value taken under the create rule (we own the +1 reference, released on drop).
    #![allow(unsafe_code)]

    use core_foundation::base::TCFType;
    use core_foundation::boolean::CFBoolean;
    use core_foundation::number::CFNumber;
    use core_foundation::propertylist::CFPropertyList;
    use core_foundation::string::CFString;
    use core_foundation_sys::preferences::{CFPreferencesAppValueIsForced, CFPreferencesCopyAppValue};

    use super::{Source, Value};

    pub struct Preferences {
        domain: CFString,
        name: String,
    }

    impl Preferences {
        pub fn new(domain: &str) -> Preferences {
            Preferences {
                domain: CFString::new(domain),
                name: domain.to_string(),
            }
        }
    }

    impl Source for Preferences {
        fn value(&self, key: &str) -> Option<Value> {
            let key = CFString::new(key);
            // SAFETY: both arguments are valid CFStrings that outlive the call; the result is null or a new reference
            // (the "Copy" rule), which `wrap_under_create_rule` takes ownership of.
            let raw =
                unsafe { CFPreferencesCopyAppValue(key.as_concrete_TypeRef(), self.domain.as_concrete_TypeRef()) };
            if raw.is_null() {
                return None;
            }
            // SAFETY: non-null and owned by us (see above).
            let value = unsafe { CFPropertyList::wrap_under_create_rule(raw) };
            if let Some(text) = value.downcast::<CFString>() {
                return Some(Value::Text(text.to_string()));
            }
            if let Some(flag) = value.downcast::<CFBoolean>() {
                return Some(Value::Bool(flag.into()));
            }
            value
                .downcast::<CFNumber>()
                .and_then(|number| number.to_i64())
                .map(Value::Number)
        }

        fn is_forced(&self, key: &str) -> bool {
            let key = CFString::new(key);
            // SAFETY: both arguments are valid CFStrings that outlive the call; the result is a plain Boolean.
            unsafe { CFPreferencesAppValueIsForced(key.as_concrete_TypeRef(), self.domain.as_concrete_TypeRef()) != 0 }
        }

        fn describe(&self) -> String {
            format!("macOS preferences, domain {}", self.name)
        }
    }
}

#[cfg(windows)]
mod registry {
    //! Group Policy's registry key. Values under `HKLM\Software\Policies\Nexus` (machine) win over
    //! `HKCU\Software\Policies\Nexus` (user); both are policy (forced), as only administrators can write them.
    //! Not yet run on Windows (CI builds it; README.md, "What's left").

    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};

    use super::{Source, Value, WINDOWS_KEY};

    pub struct Registry;

    fn read(hive: winreg::HKEY, key: &str) -> Option<Value> {
        let policy = RegKey::predef(hive)
            .open_subkey_with_flags(WINDOWS_KEY, KEY_READ)
            .ok()?;
        if let Ok(number) = policy.get_value::<u32, _>(key) {
            return Some(Value::Number(i64::from(number)));
        }
        policy.get_value::<String, _>(key).ok().map(Value::Text)
    }

    impl Source for Registry {
        fn value(&self, key: &str) -> Option<Value> {
            read(HKEY_LOCAL_MACHINE, key).or_else(|| read(HKEY_CURRENT_USER, key))
        }

        fn is_forced(&self, key: &str) -> bool {
            self.value(key).is_some()
        }

        fn describe(&self) -> String {
            format!(r"Group Policy, HKLM\{WINDOWS_KEY}")
        }
    }
}

#[cfg(test)]
pub mod tests {
    use std::collections::{HashMap, HashSet};

    use super::*;

    /// A map of preferences, some forced.
    #[derive(Default)]
    pub struct Map {
        pub values: HashMap<String, Value>,
        pub forced: HashSet<String>,
    }

    impl Map {
        pub fn with(mut self, key: &str, value: Value, forced: bool) -> Map {
            self.values.insert(key.into(), value);
            if forced {
                self.forced.insert(key.into());
            }
            self
        }
    }

    impl Source for Map {
        fn value(&self, key: &str) -> Option<Value> {
            self.values.get(key).cloned()
        }
        fn is_forced(&self, key: &str) -> bool {
            self.forced.contains(key)
        }
        fn describe(&self) -> String {
            "test".into()
        }
    }

    #[test]
    fn defaults_without_anything() {
        let policy = Policy::merge(&Map::default(), None, "/m.json");
        assert_eq!(policy.managed, None);
        assert!(policy.allow_organization_switching);
        assert!(policy.allow_local_cache && policy.global_shortcut_enabled && policy.screen_capture_enabled);
        assert!(policy.hooks_enabled);
        assert_eq!(policy.launch_at_login, None);
        assert!(policy.forced.is_empty());
    }

    #[test]
    fn a_forced_gateway_wins_and_locks() {
        let file = ManagedConfig {
            url: Some("https://from-file.example".into()),
            org: Some("file-org".into()),
            ..ManagedConfig::default()
        };
        let source = Map::default()
            .with(key::GATEWAY_URL, Value::Text("nexus.acme.example/".into()), true)
            .with(key::ORGANIZATION, Value::Text("acme".into()), false);
        let policy = Policy::merge(&source, Some(file), "/m.json");
        let managed = policy.managed.clone().expect("managed");
        assert_eq!(managed.url.as_deref(), Some("https://nexus.acme.example"));
        assert!(managed.lock_url);
        // The person's own Organization loses to the file's.
        assert_eq!(policy.organization.as_deref(), Some("file-org"));
        assert_eq!(policy.forced, vec![key::GATEWAY_URL.to_string()]);
        assert_eq!(policy.sources, vec!["test".to_string(), "/m.json".to_string()]);
    }

    #[test]
    fn a_persons_preference_is_a_default_not_a_lock() {
        let source = Map::default().with(key::GATEWAY_URL, Value::Text("http://127.0.0.1:4741".into()), false);
        let policy = Policy::merge(&source, None, "/m.json");
        let managed = policy.managed.expect("managed");
        assert_eq!(managed.url.as_deref(), Some("http://127.0.0.1:4741"));
        assert!(!managed.lock_url);
    }

    #[test]
    fn switches_from_bools_numbers_and_text() {
        let source = Map::default()
            .with(key::ALLOW_LOCAL_CACHE, Value::Number(0), true)
            .with(key::GLOBAL_SHORTCUT_ENABLED, Value::Text("no".into()), false)
            .with(key::LAUNCH_AT_LOGIN, Value::Bool(true), false)
            .with(key::SCREEN_CAPTURE_ENABLED, Value::Bool(false), true)
            .with(key::HOOKS_ENABLED, Value::Number(0), true);
        let policy = Policy::merge(&source, None, "/m.json");
        assert!(!policy.screen_capture_enabled);
        assert!(!policy.hooks_enabled && policy.is_forced(key::HOOKS_ENABLED));
        assert!(policy.is_forced(key::SCREEN_CAPTURE_ENABLED));
        assert!(!policy.allow_local_cache);
        assert!(!policy.global_shortcut_enabled);
        // Launch at login is applied only when forced; otherwise it is the person's choice.
        assert_eq!(policy.launch_at_login, None);
        let forced = Map::default().with(key::LAUNCH_AT_LOGIN, Value::Number(1), true);
        assert_eq!(Policy::merge(&forced, None, "").launch_at_login, Some(true));
    }

    #[test]
    fn switches_read_on_off_enabled_disabled() {
        let source = Map::default()
            .with(key::ALLOW_LOCAL_CACHE, Value::Text("Off".into()), true)
            .with(key::HOOKS_ENABLED, Value::Text("disabled".into()), true)
            .with(key::LAUNCH_AT_LOGIN, Value::Text(" Enabled ".into()), true)
            .with(key::SCREEN_CAPTURE_ENABLED, Value::Text("on".into()), true);
        let policy = Policy::merge(&source, None, "");
        assert!(!policy.allow_local_cache && !policy.hooks_enabled);
        assert!(policy.screen_capture_enabled);
        assert_eq!(policy.launch_at_login, Some(true));
        assert!(policy.errors.is_empty());
    }

    #[test]
    fn a_forced_switch_the_app_cannot_read_is_off_and_reported() {
        let switches = [
            key::ALLOW_ORGANIZATION_SWITCHING,
            key::ALLOW_LOCAL_CACHE,
            key::GLOBAL_SHORTCUT_ENABLED,
            key::LAUNCH_AT_LOGIN,
            key::SCREEN_CAPTURE_ENABLED,
            key::HOOKS_ENABLED,
        ];
        let source = switches.iter().fold(Map::default(), |map, key| {
            map.with(key, Value::Text("nope".into()), true)
        });
        let policy = Policy::merge(&source, None, "");
        assert!(!policy.allow_organization_switching && !policy.allow_local_cache);
        assert!(!policy.global_shortcut_enabled && !policy.screen_capture_enabled && !policy.hooks_enabled);
        assert_eq!(policy.launch_at_login, Some(false));
        assert_eq!(policy.errors.len(), switches.len());
        for key in switches {
            assert!(policy.is_forced(key), "{key} is shown as managed");
            assert!(
                policy.errors.iter().any(|error| error.starts_with(key)),
                "{key} is reported"
            );
        }
        // The person's own unreadable value keeps the default.
        let own = Map::default().with(key::HOOKS_ENABLED, Value::Text("nope".into()), false);
        let policy = Policy::merge(&own, None, "");
        assert!(policy.hooks_enabled && policy.errors.is_empty());
    }

    #[test]
    fn the_highest_mode_fails_closed_and_the_lower_source_holds() {
        use PermissionMode::{Auto, Default as Ask, Plan};
        let set = |value: Value, forced| Map::default().with(key::MAX_PERMISSION_MODE, value, forced);
        let merged = |source: &Map| Policy::merge(source, None, "");
        assert_eq!(merged(&Map::default()).max_permission_mode, None);
        let auto = merged(&set(Value::Text(" auto ".into()), true));
        assert_eq!(auto.max_permission_mode, Some(Auto));
        assert!(auto.is_forced(key::MAX_PERMISSION_MODE) && auto.errors.is_empty());
        // Forced and unreadable: the least, and said. The person's own unreadable value is no limit.
        for value in [
            Value::Text("Ask".into()),
            Value::Text("".into()),
            Value::Number(3),
            Value::Bool(true),
        ] {
            let policy = merged(&set(value.clone(), true));
            assert_eq!(policy.max_permission_mode, Some(Plan), "{value:?}");
            assert!(policy.errors[0].starts_with(key::MAX_PERMISSION_MODE));
            assert_eq!(merged(&set(value, false)).max_permission_mode, None);
        }
        let file = |mode| {
            let limits = OrgLimits {
                max_mode: Some(mode),
                agents: None,
            };
            (limits, Vec::new())
        };
        assert_eq!(auto.clone().with_limits(file(Ask)).max_permission_mode, Some(Ask));
        let from_file = Policy::default().with_limits(file(Ask));
        assert!(from_file.is_forced(key::MAX_PERMISSION_MODE));
        assert_eq!(
            merged(&set(Value::Text("plan".into()), true))
                .with_limits(file(Auto))
                .max_permission_mode,
            Some(Plan)
        );
        assert_eq!(auto.with_limits(Default::default()).max_permission_mode, Some(Auto));
    }

    #[test]
    fn the_allowed_agents_fail_closed_and_both_sources_must_allow_one() {
        use nexus_workbench::event::SessionAgent::{Claude, Codex, Nexus};
        let set = |value: Value, forced| {
            let source = Map::default().with(key::ALLOWED_AGENTS, value, forced);
            Policy::merge(&source, None, "")
        };
        let ids = |policy: &Policy| policy.allowed_agents.map(|agents| agents.agents().collect::<Vec<_>>());
        assert_eq!(ids(&Policy::default()), None);
        let two = set(Value::Text("codex, claude".into()), true);
        assert_eq!(ids(&two), Some(vec![Claude, Codex]));
        assert!(two.is_forced(key::ALLOWED_AGENTS) && two.errors.is_empty());
        let typo = set(Value::Text("claude, cursor".into()), true);
        assert_eq!(ids(&typo), Some(vec![Claude]));
        assert!(typo.errors[0].contains("cursor"), "{:?}", typo.errors);
        for value in [Value::Text("cursor".into()), Value::Text("".into()), Value::Bool(true)] {
            let policy = set(value.clone(), true);
            assert_eq!(ids(&policy), Some(vec![]), "{value:?}");
            assert_eq!(policy.errors.len(), 1);
            assert_eq!(ids(&set(value, false)), None);
        }
        let file = OrgLimits::from_agents(["codex", "nexus"]).0;
        assert_eq!(ids(&two.with_limits((file, vec![]))), Some(vec![Codex]));
        let from_file = Policy::default().with_limits((file, vec![]));
        assert_eq!(ids(&from_file), Some(vec![Codex, Nexus]));
    }

    #[test]
    fn switching_limited_to_the_pinned_organization() {
        let source = Map::default()
            .with(key::ORGANIZATION, Value::Text("acme".into()), true)
            .with(key::ALLOW_ORGANIZATION_SWITCHING, Value::Bool(false), true);
        let policy = Policy::merge(&source, None, "");
        assert!(policy.may_switch_to("t_1", Some("acme")));
        assert!(policy.may_switch_to("acme", None));
        assert!(!policy.may_switch_to("t_2", Some("personal-ada")));
        assert!(Policy::default().may_switch_to("t_2", None));
    }
}
