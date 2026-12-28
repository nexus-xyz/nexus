//! Each file credential that Desktop keeps on this device sits in a folder that the agent sandbox closes.
//! The list comes from the credential inventory, so a new file credential fails here until the sandbox covers it.

use std::path::{Path, PathBuf};

use nexus_credentials::{Delivery, Holder, Kind, desktop_sign_in, machine_ssh_key};
use nexus_desktop_core::agent_sandbox::{self as policy, Os};
use nexus_desktop_core::settings::APP_IDENTIFIER;

use super::desktop_closed_folders;

/// Where Desktop keeps the inventory's file `path` on `os`, or `None` when it does not keep it there.
fn kept_at(os: Os, path: &str, home: &Path, data: &Path, sealed: &Path) -> Option<PathBuf> {
    match path {
        machine_ssh_key::KEY_PATH => Some(data.join(path.replace("<machine-id>", "cm_1"))),
        desktop_sign_in::LINUX_FILE => (os == Os::Linux).then(|| home.join(".config").join(APP_IDENTIFIER).join(path)),
        desktop_sign_in::WINDOWS_SEALED_FILE => (os == Os::Windows).then(|| sealed.join(path)),
        other => panic!("Say where Desktop keeps `{other}`, and close it in the agent sandbox."),
    }
}

#[test]
fn the_sandbox_closes_every_file_credential_on_the_device() {
    let home = Path::new("/home/a");
    let data = home.join("data").join(APP_IDENTIFIER);
    let sealed = home.join("sealed");
    let files: Vec<(Kind, &str)> = Kind::ALL
        .into_iter()
        .flat_map(|kind| {
            kind.definition()
                .deliveries()
                .iter()
                .map(move |delivery| (kind, delivery))
        })
        .filter_map(|(kind, delivery)| match delivery {
            (Holder::Device, Delivery::File { path, .. }) => Some((kind, *path)),
            _ => None,
        })
        .collect();
    assert!(files.iter().any(|(kind, _)| *kind == Kind::MachineSshKey));
    for os in [Os::Mac, Os::Linux, Os::Windows] {
        let mut plan = policy::plan(os, home, &|_| None, Some(&sealed), false, None, None);
        plan.closed.extend(desktop_closed_folders(&data));
        for (kind, path) in &files {
            let Some(file) = kept_at(os, path, home, &data, &sealed) else {
                continue;
            };
            let closed = plan.closed.iter().any(|dir| file.starts_with(dir));
            let reopened = plan.open.iter().chain(&plan.read_only).any(|dir| file.starts_with(dir));
            assert!(closed && !reopened, "{os:?}: {} at {}", kind.as_str(), file.display());
        }
    }
}
