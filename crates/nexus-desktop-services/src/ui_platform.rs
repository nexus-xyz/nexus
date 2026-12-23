//! Nexus Desktop as the interface's platform (`ui/platform.rs`): a computer, so every capability, with the choices in
//! this app's settings files ([`crate::ui_saved`]). `main` installs it before the ui reads a choice.

use nexus_desktop_ui::platform::{Capabilities, Platform};
use nexus_desktop_ui::saved::Saved;

use crate::ui_saved::Files;

pub struct Native;

impl Platform for Native {
    fn capabilities(&self) -> Capabilities {
        Capabilities::DESKTOP
    }
    fn saved(&self) -> &'static dyn Saved {
        &Files
    }
}

/// Install [`Native`] as the interface's platform (`ui::platform::install`).
pub fn install() {
    nexus_desktop_ui::platform::install(&Native);
}
