//! Default-off switches for canon UI capabilities still gated for production cutover.

use std::sync::OnceLock;

/// `on` enables canon plan answers that set permission modes, "Ask the agent to fix it" on failed steps, and the
/// sub-agent group card.
pub const TRANSCRIPT_ACTIONS: &str = "NEXUS_DESKTOP_CANON_TRANSCRIPT_ACTIONS";

/// `on` enables ⇧Tab at the start of a Code prompt to cycle permission modes, and names ⇧Tab on the mode chip tooltip.
pub const SHIFT_TAB_MODES: &str = "NEXUS_DESKTOP_SHIFT_TAB_MODES";

/// Whether [`TRANSCRIPT_ACTIONS`] is on in this process.
pub fn transcript_actions() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var(TRANSCRIPT_ACTIONS).ok().as_deref() == Some("on"))
}

/// Whether [`SHIFT_TAB_MODES`] is on in this process.
pub fn shift_tab_modes() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var(SHIFT_TAB_MODES).ok().as_deref() == Some("on"))
}
