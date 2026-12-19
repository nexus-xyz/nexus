//! The app's binary. The app itself is the library next to it (`lib.rs`).

// A shipped Windows build opens no console window beside the app's own.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    nexus_desktop_gpui::run();
}

#[cfg(test)]
mod tests {
    use nexus_desktop_services::app_id;

    /// The launcher entry names the window's app_id, so the taskbar and KWin's title bar find its icon.
    #[test]
    fn the_launcher_entry_names_the_app_id() {
        let entry = include_str!("../packaging/linux/nexus-desktop-gpui.desktop");
        assert!(
            entry
                .lines()
                .any(|line| line == format!("StartupWMClass={}", app_id::DEFAULT))
        );
        assert_eq!(env!("CARGO_BIN_NAME"), app_id::DEFAULT);
    }
}
