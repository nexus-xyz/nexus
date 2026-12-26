//! The worktree clean-up (`nexus_workbench::cleanup`) in the app's own service ([`crate::local`]), by the rules in the
//! person's settings. An app that connects with version 1 runs the same sweep itself, here and on the person's servers.
//! So the service sweeps only while none is connected, and only the sessions on this computer.

use std::future::Future;
use std::time::Duration;

use nexus_desktop_core::settings_file::SettingsFile;
use nexus_workbench::api::Api;
use nexus_workbench::cleanup::{FIRST_SWEEP_AFTER, Rules, SWEEP_EVERY};

use crate::server::Hub;

/// Sweeps for as long as the service runs. Without settings there is no rule to sweep by.
pub(crate) async fn run(api: Api, hub: Hub, settings: Option<SettingsFile>) {
    let Some(settings) = settings else { return };
    let api = &api;
    let sweep = |rules: Rules| async move {
        match api.worktree_cleanup(&rules, None).await {
            Ok(report) if !report.removed.is_empty() => {
                eprintln!("nexus-host: worktrees cleaned up: {}", report.removed.len());
            }
            Ok(_) => {}
            Err(error) => eprintln!("nexus-host: worktree clean-up: {error}"),
        }
    };
    sweeps(&hub, &settings, (FIRST_SWEEP_AFTER, SWEEP_EVERY), sweep).await;
}

/// Calls `sweep` after `first`, then every `every`, with the rules saved at that moment.
async fn sweeps<S: Future<Output = ()>>(
    hub: &Hub,
    settings: &SettingsFile,
    (first, every): (Duration, Duration),
    sweep: impl Fn(Rules) -> S,
) {
    tokio::time::sleep(first).await;
    loop {
        if !hub.app_here() {
            let settings = settings.clone();
            // A file that does not read has no rules, so nothing goes.
            let rules = nexus_task::spawn_blocking(move || settings.load().worktree_cleanup)
                .await
                .ok()
                .flatten()
                .unwrap_or_default();
            // An app may have connected during the read.
            if rules.any() && !hub.app_here() {
                sweep(rules).await;
            }
        }
        tokio::time::sleep(every).await;
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    const FIRST: Duration = Duration::from_secs(60);
    const EVERY: Duration = Duration::from_secs(3600);

    fn save(settings: &SettingsFile, rules: Rules) {
        let saved = settings.change(|settings| settings.set_cleanup_rules(rules));
        saved.expect("saved");
    }

    #[tokio::test(start_paused = true)]
    async fn it_sweeps_by_the_saved_rules_while_no_app_that_sweeps_is_connected() {
        let folder = tempfile::tempdir().expect("folder");
        let settings = SettingsFile {
            path: folder.path().join("settings.json"),
        };
        let archived = Rules {
            archived: true,
            ..Rules::default()
        };
        let idle = Rules {
            idle_days: Some(30),
            ..Rules::default()
        };
        let hub = Hub::new();
        let swept = RefCell::new(Vec::new());
        let person = async {
            // Between two sweeps from here on.
            tokio::time::sleep(FIRST + EVERY / 2).await;
            assert!(swept.borrow().is_empty(), "every rule is off");

            save(&settings, archived.clone());
            tokio::time::sleep(EVERY).await;
            assert_eq!(*swept.borrow(), std::slice::from_ref(&archived));

            save(&settings, idle.clone());
            let app = hub.app_joined();
            tokio::time::sleep(EVERY * 2).await;
            assert_eq!(swept.borrow().len(), 1, "the app sweeps");

            drop(app);
            tokio::time::sleep(EVERY).await;
            assert_eq!(*swept.borrow(), [archived, idle]);

            std::fs::write(&settings.path, "{ not JSON").expect("saved");
            tokio::time::sleep(EVERY).await;
            assert_eq!(swept.borrow().len(), 2, "a file that does not read");
        };
        let sweep = |rules| {
            swept.borrow_mut().push(rules);
            std::future::ready(())
        };
        tokio::select! {
            () = person => {}
            () = sweeps(&hub, &settings, (FIRST, EVERY), sweep) => {}
        }
    }
}
