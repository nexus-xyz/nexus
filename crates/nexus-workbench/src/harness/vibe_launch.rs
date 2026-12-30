use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use crate::{
    claude_trust::{Launch, Place},
    driver::{self, Protocol},
    event::StoredEvent,
    harness::{LaunchSteps, SpawnFacts},
    mcp_servers::SessionMcp,
    process::Spawn,
    startup_memory,
};

use super::mcp;

const INSTRUCTIONS_CAP: u64 = 64 * 1024;

#[derive(Default)]
pub(super) struct Steps {
    instructions: Option<InstructionsDir>,
}

impl LaunchSteps for Steps {
    fn prepare_program(&self, spawn: &mut Spawn) -> Result<(), String> {
        spawn.program = nexus_local_agents::agents::vibe_acp_program(&spawn.program, &spawn.env, &spawn.cwd)?;
        Ok(())
    }

    fn prepare_spawn(
        &mut self,
        spawn: &mut Spawn,
        protocol: &mut dyn Protocol,
        facts: &SpawnFacts<'_>,
    ) -> Result<(), String> {
        let base = instructions_base(facts.instructions_base, facts.project_root, &spawn.cwd)?;
        let instructions = configure(
            &mut spawn.env,
            facts.session_mcp,
            &base,
            facts.project_instructions,
            facts.startup_memory,
        )?;
        protocol.additional_directories(vec![instructions.path().to_path_buf()]);
        self.instructions = Some(instructions);
        Ok(())
    }
}

pub(crate) fn project_instructions(place: Place<'_>, _: &[StoredEvent]) -> Launch {
    let folder = if place.review { place.root } else { place.folder };
    Launch {
        instructions: agents_md(folder),
        limited_project: place
            .limits_settings(|folder| super::trust::turned_on(place.root, folder))
            .then(|| place.root.to_path_buf()),
        ..Launch::default()
    }
}

fn agents_md(folder: &Path) -> Option<String> {
    let folder = folder.canonicalize().ok()?;
    let file = folder.join("AGENTS.md").canonicalize().ok()?;
    if !file.starts_with(&folder) || !file.is_file() {
        return None;
    }
    if file.metadata().ok()?.len() > INSTRUCTIONS_CAP {
        return Some("This project's AGENTS.md is too long to pass on. Read it when you need it.".into());
    }
    std::fs::read_to_string(file)
        .ok()
        .filter(|text| !text.trim().is_empty())
}

pub(super) fn instructions_base(configured: Option<&Path>, project: &Path, cwd: &Path) -> Result<PathBuf, String> {
    let roots = [project, cwd].map(|path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf()));
    let fallback = std::env::temp_dir().join("nexus-workbench");
    configured
        .into_iter()
        .chain([fallback.as_path()])
        .filter_map(|path| {
            std::fs::create_dir_all(path).ok()?;
            path.canonicalize().ok()
        })
        .find(|path| roots.iter().all(|root| !path.starts_with(root)))
        .ok_or_else(|| "Could not place Mistral Vibe's instructions outside the project.".into())
}

pub(super) fn configure(
    env: &mut HashMap<String, String>,
    mcp: &SessionMcp,
    directory: &Path,
    project: Option<&str>,
    memory: Option<&str>,
) -> Result<InstructionsDir, String> {
    mcp::configure(env, mcp);
    let mut text = driver::session_tool_instructions_for(super::ToolNames::Bare, mcp.app_servers.session_tools);
    text.push_str("\n\nCall Nexus MCP tools inside `run_typescript` as `tools.mcp_<server>.<tool>`. Vibe limits each MCP call to 60 seconds.");
    if mcp.app_servers.session_tools.is_some_and(|tools| tools.crew) {
        text.push_str(" Wait at most 50 seconds in `wait_sessions`.");
    }
    if mcp::terminal(mcp) {
        text.push_str("\n\n`bash` is disabled for this run. Use `tools.mcp_nexus_app.terminal_run({...})` instead. Set `wait_ms` to at most 50000. If the command still runs, call `terminal_read` with its id and returned `next` cursor. Keep each wait within 50000 ms until the command ends. Never start the same command a second time.");
    }
    startup_memory::append(&mut text, memory);
    if let Some(project) = project {
        text.push_str("\n\n");
        text.push_str(project);
    }
    InstructionsDir::write(directory, &text)
        .map_err(|error| format!("Could not write Mistral Vibe's session instructions: {error}"))
}

pub(super) struct InstructionsDir {
    dir: tempfile::TempDir,
    #[cfg(unix)]
    handle: std::fs::File,
}

impl InstructionsDir {
    pub(super) fn path(&self) -> &Path {
        self.dir.path()
    }

    pub(super) fn write(base: &Path, text: &str) -> std::io::Result<Self> {
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            builder.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let dir = builder.prefix("vibe-instructions-").tempdir_in(base)?;
        let file = dir.path().join("AGENTS.md");
        #[cfg(unix)]
        {
            use std::{
                io::Write as _,
                os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _},
            };
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(file)?;
            file.write_all(text.as_bytes())?;
            let handle = std::fs::File::open(dir.path())?;
            file.set_permissions(std::fs::Permissions::from_mode(0o400))?;
            handle.set_permissions(std::fs::Permissions::from_mode(0o500))?;
            Ok(Self { dir, handle })
        }
        #[cfg(not(unix))]
        {
            std::fs::write(&file, text)?;
            let mut permissions = std::fs::metadata(&file)?.permissions();
            permissions.set_readonly(true);
            std::fs::set_permissions(file, permissions)?;
            Ok(Self { dir })
        }
    }
}

impl Drop for InstructionsDir {
    fn drop(&mut self) {
        // Allow TempDir to remove the file after the run ends.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = self.handle.set_permissions(std::fs::Permissions::from_mode(0o700));
        }
        #[cfg(windows)]
        {
            let file = self.path().join("AGENTS.md");
            if let Ok(metadata) = file.symlink_metadata()
                && metadata.is_file()
            {
                let mut permissions = metadata.permissions();
                // Windows only: this clears the read-only attribute and gives no one else write access.
                #[allow(clippy::permissions_set_readonly_false)]
                permissions.set_readonly(false);
                let _ = std::fs::set_permissions(file, permissions);
            }
        }
    }
}
