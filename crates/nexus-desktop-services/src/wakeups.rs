//! What keeps the app from waking while nothing changes: the Code store's change signal, and how often the
//! polls that remain run.

use std::time::Duration;

use file_watch::{RecommendedWatcher, RecursiveMode, Watcher};
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use gpui_kit::{App, AsyncApp};

/// How often a poll runs while no Nexus window has the focus. A window that gets the focus reads again at once
/// (`Workspace::activated`), so this only bounds how stale a window nobody is looking at gets.
pub const UNFOCUSED: Duration = Duration::from_secs(30);

/// `focused` while a Nexus window has the focus, else `UNFOCUSED`.
pub fn pace(focused: Duration, cx: &AsyncApp) -> Duration {
    cx.update(|cx| paced(focused, cx))
}

/// `focused` while a Nexus window has the focus, else `idle`: for a poll the window also reads when it gets the focus,
/// so it may wait longer than [`UNFOCUSED`] meanwhile.
pub fn pace_idle(focused: Duration, idle: Duration, cx: &AsyncApp) -> Duration {
    cx.update(|cx| if has_focus(cx) { focused } else { idle })
}

fn paced(focused: Duration, cx: &App) -> Duration {
    if has_focus(cx) { focused } else { focused.max(UNFOCUSED) }
}

/// A Nexus window has the focus.
fn has_focus(cx: &App) -> bool {
    cx.active_window().is_some()
}

/// A signal each time the Code store's files change on disk (`workbench.sqlite3` and its `-wal`), whoever writes them.
/// The watcher stops when it is dropped. `None` when the folder can't be watched: the caller keeps polling.
pub fn store_changes() -> Option<(RecommendedWatcher, UnboundedReceiver<()>)> {
    sqlite_changes(&crate::paths::data_dir()?.join("workbench.sqlite3"))
}

/// A signal when approvals change in the registry.
pub fn local_acp_profile_changes() -> Option<(RecommendedWatcher, UnboundedReceiver<()>)> {
    sqlite_changes(&crate::local_acp::registry().existing_profile_database().ok()?)
}

fn sqlite_changes(path: &std::path::Path) -> Option<(RecommendedWatcher, UnboundedReceiver<()>)> {
    let name = path.file_name()?.to_str()?.to_owned();
    let dir = path.parent()?;
    let (tx, rx) = unbounded();
    let mut watcher = file_watch::recommended_watcher(move |event: file_watch::Result<file_watch::Event>| {
        let Ok(event) = event else {
            return;
        };
        let store = event.paths.iter().any(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|file| file.starts_with(&name))
        });
        if store && !event.kind.is_access() {
            let _ = tx.unbounded_send(());
        }
    })
    .ok()?;
    watcher.watch(dir, RecursiveMode::NonRecursive).ok()?;
    Some((watcher, rx))
}

/// Settings and managed policy change whether this app owns custom ACP history.
pub fn local_acp_admission_changes() -> Option<(RecommendedWatcher, UnboundedReceiver<()>)> {
    let settings = crate::desktop_settings::file();
    let (_, managed) = nexus_desktop_core::settings::managed();
    let files: Vec<_> = settings.into_iter().chain([managed]).collect();
    let paths = files.clone();
    let (tx, rx) = unbounded();
    let mut watcher = file_watch::recommended_watcher(move |event: file_watch::Result<file_watch::Event>| {
        if event.is_ok_and(|event| {
            event.need_rescan() || (!event.kind.is_access() && event.paths.iter().any(|path| paths.contains(path)))
        }) {
            let _ = tx.unbounded_send(());
        }
    })
    .ok()?;
    for parent in files.iter().filter_map(|path| path.parent()) {
        if let Err(error) = watcher.watch(parent, RecursiveMode::NonRecursive) {
            log::debug!("Could not watch local ACP admission settings: {error}");
        }
    }
    Some((watcher, rx))
}
