//! The OS inhibitor: the calls keepawake 0.6.1 made, with idle sleep blocked and, by choice, the display kept on.
//! keepawake's latest release needs zbus 5 on Linux (RUSTSEC-2026-0724). Dropping an [`Inhibitor`] releases it, on
//! the thread that acquired it (Windows execution state belongs to a thread).

const APP_NAME: &str = "Nexus";
const APP_ID: &str = "xyz.nexus.desktop";
const REASON: &str = "Agents are working in Nexus";

#[cfg(target_os = "linux")]
#[path = "inhibit/linux.rs"]
mod os;
#[cfg(target_os = "macos")]
#[path = "inhibit/macos.rs"]
mod os;
#[cfg(target_os = "windows")]
#[path = "inhibit/windows.rs"]
mod os;

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub use os::Inhibitor;

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
pub struct Inhibitor;

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
impl Inhibitor {
    pub fn acquire(_display: bool) -> Result<Self, String> {
        Err("Keeping the computer awake is not supported on this system".into())
    }
}
