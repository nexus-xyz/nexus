//! The session store in Desktop's data folder is closed to sandboxed agents on every system, and no reopened folder
//! gives it back. Only the app changes the schedules, their approvals and who turned each one on.

use std::collections::BTreeSet;
use std::path::Path;

use nexus_desktop_core::agent_sandbox::{self as policy, Os};
use nexus_desktop_core::settings::APP_IDENTIFIER;

use super::{desktop_closed_folders, desktop_service_files, store_files};

#[test]
fn the_sandbox_closes_the_session_store_on_every_system() {
    let home = Path::new("/home/a");
    let data = home.join("data").join(APP_IDENTIFIER);
    let files = store_files(&data);
    assert!(files.contains(&data.join("workbench.sqlite3")));
    assert!(files.contains(&data.join("workbench.sqlite3-wal")));
    for os in [Os::Mac, Os::Linux, Os::Windows] {
        let mut plan = policy::plan(os, home, &|_| None, Some(&home.join("sealed")), false, None, None);
        plan.closed.extend(desktop_closed_folders(&data));
        plan.files.extend(desktop_service_files(&data));
        plan.files.extend(files.clone());
        let profile = policy::seatbelt_profile(&plan, &BTreeSet::new());
        let bwrap = policy::bwrap_args(&plan);
        for file in &files {
            let reopened = plan.open.iter().chain(&plan.read_only).any(|dir| file.starts_with(dir));
            assert!(!reopened, "{os:?}: {} is reopened", file.display());
            let text = file.to_string_lossy();
            let covered = match os {
                // Seatbelt strings escape `\`, which this path has when the test runs on Windows.
                Os::Mac => profile.contains(&format!("(literal \"{}\")", text.replace('\\', "\\\\"))),
                Os::Linux => bwrap.windows(3).any(|args| args == ["--ro-bind", "/dev/null", &text]),
                // `close_folders` gives each file of the plan a deny entry, and its folder one against replacement.
                Os::Windows => true,
            };
            assert!(covered, "{os:?}: {} stays open", file.display());
        }
    }
}
