//! `nexus-host project-copy`: makes the copy of a project that new cloud machines start from
//! ([`nexus_workbench::cloud_setup::project_copy`]). Gateway runs it on a machine that belongs to nobody, then saves the
//! machine's disk.
//!
//! The order comes on standard input, since it holds the repositories' tokens and the project's secrets: a command line
//! and an environment can be read by others on the machine. The answer is one line of JSON on standard output, what the
//! copy holds. A failure says why on standard error, with no secret in it.

use std::path::PathBuf;

use nexus_workbench::cloud_setup::project_copy::{self, Order};
use nexus_workbench::process::Shell;
use tokio::io::AsyncReadExt;

use crate::files::Paths;

pub const COMMAND: &str = "project-copy";

/// The longest order that is read.
const LONGEST: u64 = 4 * 1024 * 1024;

pub async fn command(paths: &Paths, home: PathBuf) -> Result<(), String> {
    // A disk with a person's sign-in on it is never one to copy.
    if [paths.credentials(), paths.cloud()].iter().any(|file| file.exists()) {
        return Err("This machine is signed in to Nexus: no copy is made of it.".into());
    }
    #[cfg(target_os = "linux")]
    crate::cloud::keep_memory_private();
    let mut text = String::new();
    tokio::io::stdin()
        .take(LONGEST)
        .read_to_string(&mut text)
        .await
        .map_err(|error| format!("Could not read the order: {error}"))?;
    // serde's own message can repeat a part of the text, which holds secrets.
    let order: Order = serde_json::from_str(&text).map_err(|error| {
        format!(
            "The order is not one: line {}, column {}.",
            error.line(),
            error.column()
        )
    })?;
    drop(text);
    // Shallow clones, as on the machines that start from the copy.
    nexus_workbench::clone::blobless_when(Some(home.clone()));
    let path = crate::gateway::agent_env(&Shell::Login)
        .remove("PATH")
        .unwrap_or_default();
    let runtime = tokio::runtime::Handle::current();
    let copy = nexus_task::spawn_blocking(move || project_copy::make(order, &home, &path, &runtime))
        .await
        .map_err(|error| format!("The copy stopped: {error}"))??;
    let line = serde_json::to_string(&copy).map_err(|error| error.to_string())?;
    println!("{line}");
    Ok(())
}
