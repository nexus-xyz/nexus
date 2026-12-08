//! A personal setting the organization locked: the row shows the lock and who locked it ("Locked by Ana Souza", drawn
//! as [`locked::reason`]), and its control does nothing. The locks come with the organization's settings
//! (`GET /v1/orgs/settings`, `personalLocks`, read by `nexus_desktop_core::org_locks`); the window keeps the last read
//! here, for every page. Gateway does not send the field yet, so nothing is locked until it does.

use gpui_kit::*;
use nexus_desktop_core::org_locks::{LockedSetting, OrgLock, OrgLocks, org_locks_of};
use serde_json::Value;

use super::locked;
use crate::palette::Palette;

struct Current(OrgLocks);

impl Global for Current {}

/// The organization's settings were read: keep its locks. None (no answer, or another organization) locks nothing.
pub fn set(settings: Option<&Value>, cx: &mut App) {
    let locks = settings.map(org_locks_of).unwrap_or_default();
    if cx.try_global::<Current>().map(|current| &current.0) != Some(&locks) {
        cx.set_global(Current(locks));
        cx.refresh_windows();
    }
}

/// The lock on `setting`, if the organization holds one.
pub fn lock(setting: LockedSetting, cx: &App) -> Option<OrgLock> {
    cx.try_global::<Current>()
        .and_then(|current| current.0.get(setting))
        .cloned()
}

/// The lock beside a row: a lock icon and "Locked by Ana Souza".
pub fn reason(lock: &OrgLock, palette: Palette) -> Div {
    locked::reason(lock.reason(), palette)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use serde_json::json;

    #[gpui_kit::test]
    fn a_read_keeps_the_locks_and_another_organization_drops_them(cx: &mut TestAppContext) {
        cx.update(|cx| {
            assert!(lock(LockedSetting::PersonalMemory, cx).is_none());
            let body = json!({"personalLocks": [
                {"setting": "personalMemory", "value": false, "lockedBy": {"name": "Ana Souza"}},
            ]});
            set(Some(&body), cx);
            let memory = lock(LockedSetting::PersonalMemory, cx).expect("locked");
            assert_eq!(memory.reason(), "Locked by Ana Souza");
            assert!(lock(LockedSetting::CrashReports, cx).is_none());
            set(None, cx);
            assert!(lock(LockedSetting::PersonalMemory, cx).is_none());
        });
    }
}
