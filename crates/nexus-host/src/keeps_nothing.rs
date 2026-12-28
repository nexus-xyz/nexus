//! A computer whose organization keeps nothing on it: the managed `AllowLocalCache` is off. The local engine saves its
//! sessions on disk, so no session starts on it there, whichever app started the engine. The sessions already saved
//! can still be listed, read and deleted. The desktop app keeps its sessions in memory there, and does not ask here.

use std::sync::OnceLock;

/// Said to the person in place of the start.
pub const REFUSAL: &str =
    "Your organization keeps nothing on this computer (AllowLocalCache), so no session can start here.";

static POLICY: OnceLock<fn() -> bool> = OnceLock::new();

/// Replaces the computer's own policy with `allows_local_cache`, once: a test cannot set the real one.
pub fn set_policy(allows_local_cache: fn() -> bool) {
    let _ = POLICY.set(allows_local_cache);
}

/// Why no session may start on this computer's engine now; None: it may. It reads the policy as the desktop app does.
pub fn refusal() -> Option<&'static str> {
    // Called as OnceLock::get: the desktop API inventory reads a method named get as a Gateway call.
    let allowed = match OnceLock::get(&POLICY) {
        Some(allows_local_cache) => allows_local_cache(),
        None => nexus_desktop_core::settings::managed().0.allow_local_cache,
    };
    (!allowed).then_some(REFUSAL)
}
