use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use crate::{
    claude_trust::{Launch, Place},
    driver,
    event::StoredEvent,
    mcp_servers::SessionMcp,
    startup_memory,
};

use super::mcp;

pub(crate) fn program(vibe: &Path, env: &HashMap<String, String>, cwd: &Path) -> Result<PathBuf, String> {
    let vibe = vibe
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .map(|_| cwd.join(vibe));
    let path = env.get("PATH").or_else(|| {
        cfg!(windows)
            .then(|| env.iter().find(|(key, _)| key.eq_ignore_ascii_case("PATH")))
            .flatten()
            .map(|(_, value)| value)
    });
    let name = if cfg!(windows) { "vibe-acp.exe" } else { "vibe-acp" };
    vibe.as_deref()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .into_iter()
        .chain(
            std::iter::once_with(|| {
                vibe.as_ref()?
                    .canonicalize()
                    .ok()
                    .and_then(|path| path.parent().map(Path::to_path_buf))
            })
            .flatten(),
        )
        .chain(
            path.into_iter()
                .flat_map(std::env::split_paths)
                .filter(|entry| !entry.as_os_str().is_empty()),
        )
        .map(|dir| cwd.join(dir).join(name))
        .find(|candidate| executable(candidate))
        .ok_or_else(|| "Mistral Vibe's vibe-acp is missing. Update or reinstall Mistral Vibe, then try again.".into())
}

fn executable(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else { return false };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if metadata.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    metadata.is_file()
}

pub(crate) fn project_instructions(place: Place<'_>, _: &[StoredEvent]) -> Launch {
    let folder = if place.review { place.root } else { place.folder };
    Launch {
        instructions: crate::claude_trust::agents_md(folder),
        ..Launch::default()
    }
}

pub(crate) fn instructions_base(configured: Option<&Path>, project: &Path, cwd: &Path) -> Result<PathBuf, String> {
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

pub(crate) fn configure(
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

pub(crate) struct InstructionsDir {
    dir: tempfile::TempDir,
    #[cfg(unix)]
    handle: std::fs::File,
}

impl InstructionsDir {
    pub(crate) fn path(&self) -> &Path {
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
                permissions.set_readonly(false);
                let _ = std::fs::set_permissions(file, permissions);
            }
        }
    }
}
