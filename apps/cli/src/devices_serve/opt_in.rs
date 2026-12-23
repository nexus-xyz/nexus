//! The service follows the person's answer to "Enable Remote control on this computer?" on a computer with no desktop
//! app. A yes (after `nexus auth login`, or `nexus devices control on`) installs `nexus devices serve` at login and
//! starts it, so the phone can start sessions here with no extra step. `nexus devices control off`, a no and
//! `nexus auth logout` stop it and remove it. They remove only a service that a yes installed: a marker in the
//! service's folder records that. A service the person installed with `--install` stays theirs.
//!
//! Where the desktop app keeps a store, the desktop app answers the phone, and a yes installs nothing.

use std::path::{Path, PathBuf};

use super::install::{self, Manager};

/// The marker in the service's folder: a yes installed the service.
const MARKER: &str = "installed-by-remote-control";

/// What a yes did to the service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Started {
    /// It installed the service and started it.
    Installed,
    /// The service was installed already.
    Already,
    /// The desktop app answers the phone on this computer.
    Desktop,
    /// No service manager here (Windows): the person runs `nexus devices serve`.
    Unsupported,
    /// The service could not be installed or started.
    Failed(String),
}

/// This computer, as the service's install sees it. The start and stop run the service manager: a test gives fakes.
pub struct Machine<'a> {
    pub manager: Option<Manager>,
    pub home: &'a Path,
    /// The service's folder: its marker and its log.
    pub dir: &'a Path,
    /// The desktop app keeps a store here.
    pub desktop: bool,
    pub program: Option<PathBuf>,
    pub env: Vec<(&'static str, String)>,
    pub start: &'a dyn Fn(Manager, &Path) -> Result<(), String>,
    pub stop: &'a dyn Fn(Manager) -> Result<(), String>,
}

impl Machine<'_> {
    /// After a yes: installs and starts the service, unless the desktop app or a service already answers the phone.
    pub fn yes(&self) -> Started {
        if self.desktop {
            return Started::Desktop;
        }
        let Some(manager) = self.manager else {
            return Started::Unsupported;
        };
        if install::installed(manager, self.home) {
            return Started::Already;
        }
        let Some(program) = self.program.as_deref() else {
            return Started::Failed("Could not find this nexus binary.".into());
        };
        let marker = self.dir.join(MARKER);
        let log = self.dir.join("serve.log");
        let written = std::fs::create_dir_all(self.dir)
            // The marker goes first: a service written without it would outlive a withdrawal.
            .and_then(|()| std::fs::write(&marker, b""))
            .and_then(|()| {
                install::write(
                    manager,
                    self.home,
                    &install::Service {
                        program,
                        env: self.env.clone(),
                        log: &log,
                    },
                )
            });
        let path = match written {
            Ok(path) => path,
            Err(error) => {
                self.withdrawn();
                return Started::Failed(format!("Could not write the service file: {error}"));
            }
        };
        match (self.start)(manager, &path) {
            Ok(()) => Started::Installed,
            Err(error) => {
                self.withdrawn();
                Started::Failed(error)
            }
        }
    }

    /// After a no, an off or a sign-out: stops and removes the service a yes installed. True when it removed one.
    pub fn withdrawn(&self) -> bool {
        let marker = self.dir.join(MARKER);
        if !marker.is_file() {
            return false;
        }
        let Some(manager) = self.manager else {
            let _ = std::fs::remove_file(&marker);
            return false;
        };
        let path = manager.path(self.home);
        let was = path.is_file();
        if was {
            let _ = (self.stop)(manager);
            let _ = std::fs::remove_file(&path);
        }
        // The marker goes last: a service left after a failed removal is still removed at the next withdrawal.
        if !path.is_file() {
            let _ = std::fs::remove_file(&marker);
        }
        was
    }
}

/// `nexus devices serve --install`: the service is the person's now, and a withdrawal leaves it.
pub fn adopt(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(MARKER));
}

/// Runs `work` on this computer, with its real service manager.
fn here<T>(ctx: &crate::Context, work: impl FnOnce(&Machine) -> T) -> T {
    let places = super::Places::of(ctx);
    let program = ctx.exe_path.clone().or_else(|| std::env::current_exe().ok());
    work(&Machine {
        manager: Manager::here(),
        home: &places.home,
        dir: &places.dir,
        desktop: places.desktop.is_some(),
        program,
        env: super::service_env(ctx),
        start: &install::start,
        stop: &install::stop,
    })
}

/// After the person said yes on this computer: the service answers the phone from now on. Says what happened.
pub fn after_yes(ctx: &crate::Context, say: &dyn Fn(&str)) {
    match here(ctx, |machine| machine.yes()) {
        Started::Installed => {
            say("Your phone can start sessions on this computer now: `nexus devices serve` runs, and starts at login.");
            if super::folders(&super::dir(ctx).join(super::STORE_FILE)).is_empty() {
                say(super::NO_FOLDERS);
            }
        }
        Started::Unsupported => say(super::BY_HAND),
        Started::Failed(error) => say(&format!(
            "Your phone cannot start sessions here yet: {error} Run `nexus devices serve --install` to try again."
        )),
        Started::Already | Started::Desktop => {}
    }
}

/// After the person took a yes back, or signed out: the service a yes installed stops and goes.
pub fn after_withdrawal(ctx: &crate::Context, say: &dyn Fn(&str)) {
    if here(ctx, |machine| machine.withdrawn()) {
        say("`nexus devices serve` stopped, and no longer starts at login.");
    }
}

#[cfg(all(test, unix))]
#[path = "opt_in_tests.rs"]
mod tests;
