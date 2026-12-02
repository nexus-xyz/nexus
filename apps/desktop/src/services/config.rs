//! The app's `NEXUS_*` environment settings, one typed accessor each.
//!
//! Every accessor reads the environment when it is called, with the parsing and default its call site had before,
//! so a test that sets a variable at run time and code that reads it at one moment both behave as they did.
//! New settings go here; a view or a feature does not call `std::env::var("NEXUS_...")` itself.
//! Settings are moved here a batch at a time: [`NAMES`] lists the ones that are.

// Some settings are read on one platform or in one kind of build only.
#![allow(dead_code)]

use std::ffi::OsString;

const CEF_SANDBOX: &str = "NEXUS_CEF_SANDBOX";
const DESKTOP_APP_ID: &str = "NEXUS_DESKTOP_APP_ID";
const DESKTOP_GUEST_TURNSTILE_TOKEN: &str = "NEXUS_DESKTOP_GUEST_TURNSTILE_TOKEN";
const DESKTOP_KEYCHAIN_SERVICE: &str = "NEXUS_DESKTOP_KEYCHAIN_SERVICE";
const DESKTOP_RECORD: &str = "NEXUS_DESKTOP_RECORD";
const GPUI_UPDATE: &str = "NEXUS_GPUI_UPDATE";
const LAYOUT_DUMP: &str = "NEXUS_LAYOUT_DUMP";
const ONBOARDING: &str = "NEXUS_ONBOARDING";
const SERVO_HOST: &str = "NEXUS_SERVO_HOST";
const UI_WATCHDOG: &str = "NEXUS_UI_WATCHDOG";
const WEB_CHROME_FLAGS: &str = "NEXUS_WEB_CHROME_FLAGS";
const WEB_CONSOLE: &str = "NEXUS_WEB_CONSOLE";
const WEB_ENGINE: &str = "NEXUS_WEB_ENGINE";
const WEB_RING_QUEUE: &str = "NEXUS_WEB_RING_QUEUE";
const WEB_SELFTEST: &str = "NEXUS_WEB_SELFTEST";
const WEB_TRACE: &str = "NEXUS_WEB_TRACE";
const WEB_TRACE_FILE: &str = "NEXUS_WEB_TRACE_FILE";

/// Every setting read through this module.
pub(crate) const NAMES: &[&str] = &[
    CEF_SANDBOX,
    DESKTOP_APP_ID,
    DESKTOP_GUEST_TURNSTILE_TOKEN,
    DESKTOP_KEYCHAIN_SERVICE,
    DESKTOP_RECORD,
    GPUI_UPDATE,
    LAYOUT_DUMP,
    ONBOARDING,
    SERVO_HOST,
    UI_WATCHDOG,
    WEB_CHROME_FLAGS,
    WEB_CONSOLE,
    WEB_ENGINE,
    WEB_RING_QUEUE,
    WEB_SELFTEST,
    WEB_TRACE,
    WEB_TRACE_FILE,
];

fn is(name: &str, expected: &str) -> bool {
    std::env::var(name).is_ok_and(|value| value == expected)
}

/// A path setting: unset or empty means none.
fn path(name: &str) -> Option<OsString> {
    std::env::var_os(name).filter(|path| !path.is_empty())
}

// Web views

/// `NEXUS_CEF_SANDBOX=1` asks for the browser engine's sandbox.
pub(crate) fn cef_sandbox_on() -> bool {
    is(CEF_SANDBOX, "1")
}

/// The web self-test mode as written (`surface`, `surface-cpu`), if set to valid text.
pub(crate) fn web_selftest() -> Option<String> {
    std::env::var(WEB_SELFTEST).ok()
}

/// `NEXUS_WEB_SELFTEST=surface`: the Windows self-test is on.
pub(crate) fn web_selftest_is_surface() -> bool {
    is(WEB_SELFTEST, "surface")
}

/// Web tracing in the macOS self-test: set, not empty and not `0`.
pub(crate) fn web_trace_unless_off() -> bool {
    std::env::var(WEB_TRACE).is_ok_and(|value| !value.is_empty() && value != "0")
}

/// `NEXUS_WEB_TRACE=1`: web tracing in the host and the Windows self-test.
pub(crate) fn web_trace_is_one() -> bool {
    is(WEB_TRACE, "1")
}

/// The file web trace lines are appended to; unset or empty means stderr.
pub(crate) fn web_trace_file() -> Option<OsString> {
    path(WEB_TRACE_FILE)
}

/// `NEXUS_WEB_RING_QUEUE=compute`: the frame ring asks for a compute-only queue family.
pub(crate) fn web_ring_queue_is_compute() -> bool {
    is(WEB_RING_QUEUE, "compute")
}

/// `NEXUS_WEB_ENGINE=servo`: pages use Servo instead of CEF.
pub(crate) fn web_engine_is_servo() -> bool {
    is(WEB_ENGINE, "servo")
}

/// Where `nexus-servo-host` is, when set (even to an empty value).
pub(crate) fn servo_host() -> Option<OsString> {
    std::env::var_os(SERVO_HOST)
}

/// Extra `--trace-*` switches for the web engine in a debug build, space separated; empty when unset.
pub(crate) fn web_chrome_flags() -> String {
    std::env::var(WEB_CHROME_FLAGS).unwrap_or_default()
}

/// Whether the web console is echoed to stderr: set to anything.
pub(crate) fn web_console_on() -> bool {
    std::env::var_os(WEB_CONSOLE).is_some()
}

// Development and checks

/// Where the layout dump is written; unset or empty means no dump.
pub(crate) fn layout_dump_path() -> Option<OsString> {
    path(LAYOUT_DUMP)
}

/// `NEXUS_DESKTOP_RECORD=<seconds>`: record the screen that long after launch.
pub(crate) fn record_seconds() -> Option<u64> {
    std::env::var(DESKTOP_RECORD)
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
}

/// `NEXUS_GPUI_UPDATE=ready`: a development build shows an update as ready.
pub(crate) fn gpui_update_is_ready() -> bool {
    is(GPUI_UPDATE, "ready")
}

// Identity and diagnostics

/// The launcher identity Linux matches windows by, as written; the caller checks it is usable.
pub(crate) fn desktop_app_id() -> Option<String> {
    std::env::var(DESKTOP_APP_ID).ok()
}

/// The keychain service name to use instead of the default, if set to valid text.
pub(crate) fn keychain_service() -> Option<String> {
    std::env::var(DESKTOP_KEYCHAIN_SERVICE).ok()
}

/// `NEXUS_UI_WATCHDOG=1`: a release build runs the UI stall watchdog too.
pub(crate) fn ui_watchdog_is_on() -> bool {
    is(UI_WATCHDOG, "1")
}

// Sign-in and onboarding

/// `NEXUS_ONBOARDING=1` (or `true`): the onboarding flow is shown at launch.
pub(crate) fn onboarding_forced() -> bool {
    std::env::var(ONBOARDING).is_ok_and(|value| value == "1" || value == "true")
}

/// A fixed Turnstile token for the guest challenge; unset or blank means none.
pub(crate) fn guest_turnstile_token() -> Option<String> {
    std::env::var(DESKTOP_GUEST_TURNSTILE_TOKEN)
        .ok()
        .filter(|token| !token.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::NAMES;

    #[test]
    fn names_are_unique_nexus_settings() {
        let mut seen = std::collections::HashSet::new();
        for name in NAMES {
            assert!(name.starts_with("NEXUS_"), "{name}");
            assert!(seen.insert(*name), "{name} is listed twice");
        }
    }
}
