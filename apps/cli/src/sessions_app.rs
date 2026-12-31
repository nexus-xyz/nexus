//! `nexus sessions` with Nexus for desktop on this computer: the commands reach the app's engine as they reach the CLI's
//! own ([`super::engine`]). The engine lets other programs in only while the person allows it: Settings › Privacy ›
//! "Let other apps control sessions" (nexus-host's `outside`). Then it keeps a token for them, and where it listens, in
//! a file of its data folder.
//!
//! - The CLI never signs the app's engine in, and never stops or replaces it: the engine refuses that to other programs.
//! - Run in a Nexus session, the CLI only reads: a change needs a person outside the session.

use std::path::{Path, PathBuf};

use nexus_remote::local::SocketAccess;
use serde::Deserialize;

use super::DESKTOP_UNAVAILABLE;
use crate::Context;
use crate::error::{CliError, Error};

/// The app's own name for its folders (apps/desktop-next/src/host/paths.ts `APP_ID`).
const APP_ID: &str = "xyz.nexus.desktop-electron";
const CLOSED: &str = "Nexus for desktop is not running, or it does not let other apps control its sessions.";
const CLOSED_HINT: &str = "Open Nexus and turn on Settings › Privacy › Let other apps control sessions.";

/// The app's engine folder, when the app is on this computer: `NEXUS_DESKTOP_DATA_DIR`, else where the app keeps it
/// (paths.ts `dataDir`).
pub(super) fn data(ctx: &Context) -> Option<PathBuf> {
    let named = ctx.var("NEXUS_DESKTOP_DATA_DIR").filter(|dir| !dir.is_empty());
    let dir = match named {
        Some(dir) => PathBuf::from(dir),
        None => kept_in(ctx)?,
    };
    dir.is_dir().then_some(dir)
}

fn kept_in(ctx: &Context) -> Option<PathBuf> {
    let absolute = |name: &str| ctx.var(name).map(PathBuf::from).filter(|dir| dir.is_absolute());
    if cfg!(windows) {
        let local =
            absolute("LOCALAPPDATA").or_else(|| Some(absolute("USERPROFILE")?.join("AppData").join("Local")))?;
        return Some(local.join(format!("{APP_ID}.engine")));
    }
    let home = absolute("HOME")?;
    if cfg!(target_os = "macos") {
        return Some(
            home.join("Library/Application Support")
                .join(format!("{APP_ID}.engine")),
        );
    }
    let shared = absolute("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
    Some(shared.join(APP_ID))
}

/// What the engine writes for other programs.
#[derive(Deserialize)]
struct Outside {
    token: String,
    #[cfg(unix)]
    socket: PathBuf,
    #[cfg(not(unix))]
    port: u16,
}

/// Where the app's engine in `data` listens, and the token it lets other programs in with.
pub(super) fn access(data: &Path) -> Result<SocketAccess, Error> {
    let text = std::fs::read_to_string(data.join(nexus_host::outside::FILE)).map_err(|_| closed())?;
    let outside: Outside = serde_json::from_str(&text).map_err(|_| closed())?;
    Ok(SocketAccess {
        #[cfg(unix)]
        socket: outside.socket,
        #[cfg(not(unix))]
        port: outside.port,
        token: outside.token,
    })
}

/// The app is not running, or it lets no other program in.
pub(super) fn closed() -> Error {
    CliError::hint(CLOSED, CLOSED_HINT)
        .with_code(DESKTOP_UNAVAILABLE)
        .into()
}
