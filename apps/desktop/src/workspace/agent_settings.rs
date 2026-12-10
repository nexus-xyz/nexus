//! The window's half of agents' settings (`nexus_workbench::app_actions::settings`): for each key on the allowlist,
//! how this build reads it and the setter its Settings control calls, so an open Settings page shows an agent's change
//! as it shows the person's. `dispatch.rs` answers `ReadSettings` and `SetSetting` here.
//!
//! The window checks again what the store's owner checked: the key is on the list and the value is one it takes. A
//! value managed policy holds (`services/managed.rs`) is refused with `policy_locked`, as its Settings row shows "Set
//! by your organization" and takes no click. A shared setting changes only while this build owns the store, as on its
//! Settings page.

use gpui_kit::*;
use nexus_desktop_core::policy::Policy;
use nexus_workbench::app_actions::settings::{self as allowed, Key};
use nexus_workbench::linked::{OrchCode, OrchError};
use serde_json::{Value, json};

use super::{ThemeChoice, Workspace};

/// One key's getter and setter in this window.
struct Setting {
    id: &'static str,
    /// The value as the Settings page shows it, in the form [`Key::check`] keeps.
    get: fn(&Workspace, &App) -> Value,
    /// The Settings control's own setter, with a value [`Key::check`] kept. Answers why it did not change.
    set: fn(&mut Workspace, &Value, &mut Window, &mut Context<Workspace>) -> Result<(), String>,
    /// Whether managed policy holds the value on this computer.
    locked: fn(&Policy) -> bool,
}

fn never(_: &Policy) -> bool {
    false
}

fn flag(value: &Value) -> Result<bool, String> {
    value.as_bool().ok_or_else(|| "It takes true or false.".to_string())
}

const SETTINGS: &[Setting] = &[
    Setting {
        id: "theme",
        get: |workspace, _| {
            json!(match workspace.theme {
                ThemeChoice::System => "system",
                ThemeChoice::Light => "light",
                ThemeChoice::Dark => "dark",
            })
        },
        set: |workspace, value, _, cx| {
            let choice = match value.as_str() {
                Some("light") => ThemeChoice::Light,
                Some("dark") => ThemeChoice::Dark,
                Some("system") => ThemeChoice::System,
                _ => return Err("It takes system, light or dark.".into()),
            };
            workspace.set_theme(choice, cx);
            Ok(())
        },
        locked: never,
    },
    Setting {
        id: "open-at-login",
        get: |_, cx| json!(crate::prefs::launch_at_login(cx)),
        set: |_, value, _, cx| crate::prefs::set_launch_at_login(cx, flag(value)?),
        locked: |policy| policy.launch_at_login.is_some(),
    },
];

/// The key `id` on the allowlist, with this window's getter and setter for it.
fn find(id: &str) -> Result<(&'static Key, &'static Setting), OrchError> {
    let key = allowed::key(id);
    let setting = SETTINGS.iter().find(|setting| setting.id == id);
    match key.zip(setting) {
        Some(found) => Ok(found),
        None => Err(OrchError::new(
            OrchCode::BadInput,
            format!("No setting is {id} for agents. setting.get with no key lists the ones there are."),
        )),
    }
}

/// `setting.get`: each of `keys` described, with its value, and `locked` when managed policy holds it.
pub(super) fn read(workspace: &Workspace, keys: &[String], policy: &Policy, cx: &App) -> Result<Value, OrchError> {
    let mut settings = Vec::with_capacity(keys.len());
    for id in keys {
        let (key, setting) = find(id)?;
        let mut entry = key.describe();
        entry["value"] = (setting.get)(workspace, cx);
        if (setting.locked)(policy) {
            entry["locked"] = json!(true);
        }
        settings.push(entry);
    }
    Ok(json!({ "settings": settings }))
}

/// `setting.set`: `key` to `value` with its Settings control's setter. Answers the value now and the value before,
/// which the undo sets back.
pub(super) fn set(
    workspace: &mut Workspace,
    id: &str,
    value: &Value,
    policy: &Policy,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<Value, OrchError> {
    let (key, setting) = find(id)?;
    let value = key.check(value)?;
    if (setting.locked)(policy) {
        return Err(OrchError::new(
            OrchCode::PolicyLocked,
            format!("Managed policy sets {id} on this computer: the person can't change it here either."),
        ));
    }
    let was = (setting.get)(workspace, cx);
    if was != value {
        (setting.set)(workspace, &value, window, cx)
            .map_err(|why| OrchError::new(OrchCode::Failed, format!("{id} did not change. {why}")))?;
    }
    let now = (setting.get)(workspace, cx);
    Ok(json!({ "key": id, "value": now, "was": was, "changed": now != was }))
}

#[cfg(test)]
mod tests {
    // Not a glob: `gpui_kit::*` brings its own `test` attribute.
    use super::{OrchCode, SETTINGS, allowed, find};

    /// Every key on the allowlist has a getter and a setter here, and nothing here is off the list.
    #[test]
    fn the_window_has_each_allowed_key_and_no_other() {
        let allowed: Vec<&str> = allowed::KEYS.iter().map(|key| key.id).collect();
        let here: Vec<&str> = SETTINGS.iter().map(|setting| setting.id).collect();
        assert_eq!(here, allowed);
    }

    /// Each key is a Settings field's anchor, so `settings.open` reaches the row that shows it.
    #[test]
    fn each_key_is_a_settings_anchor() {
        for key in allowed::KEYS {
            assert!(
                super::super::settings_registry::resolve_field(&format!("/settings/preferences#{}", key.id)).is_some()
                    || super::super::settings_registry::resolve_field(&format!("/settings/computer#{}", key.id))
                        .is_some(),
                "{} is no Settings anchor",
                key.id
            );
        }
    }

    #[test]
    fn managed_policy_locks_open_at_login() {
        use nexus_desktop_core::policy::{Value as Pref, key};
        let forced = crate::managed::tests::policy_of(&[(key::LAUNCH_AT_LOGIN, Pref::Bool(true))], None);
        let free = crate::managed::tests::policy_of(&[], None);
        let (_, login) = find("open-at-login").expect("listed");
        assert!((login.locked)(&forced));
        assert!(!(login.locked)(&free));
        let (_, theme) = find("theme").expect("listed");
        assert!(!(theme.locked)(&forced));
        assert_eq!(
            find("hooks").map(|_| ()).map_err(|error| error.code),
            Err(OrchCode::BadInput)
        );
    }
}
