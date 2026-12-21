//! What a double click on a window's title bar does. `nexus-desktop-core` reads the person's setting.

/// What a double click on a title bar does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoubleClick {
    /// Fill the screen, or back to the window's own size if it already does (maximize or restore on Linux).
    Fill,
    Minimize,
    /// The window manager's menu for the window (Linux).
    Menu,
    Nothing,
}
