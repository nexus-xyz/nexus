use std::path::{Path, PathBuf};

pub(super) fn literal(value: &str) -> bool {
    !value.contains(['\0', '\n', '\r', '$', '\x60', ';', '|', '&', '<', '>', '*', '?'])
        && !value.starts_with('~')
        && value.matches('%').count() < 2
}

pub(super) fn environment(key: &str) -> bool {
    let key = key.to_ascii_uppercase();
    let prefixes = [
        "LD_",
        "DYLD_",
        "NODE_",
        "PYTHON",
        "RUBY",
        "PERL",
        "BASH_",
        "GIT_",
        "JAVA_",
        "JDK_",
        "DOTNET_",
        "NEXUS_",
        "GCONV_",
        "LUA_",
        "SSL_",
        "OPENSSL_",
        "VIRTUAL_ENV",
        "GODEBUG",
        "RUSTC_",
        "CARGO_",
        "XDG_",
        "BUN_",
        "DENO_",
        "GEM_",
        "PHP_",
        "COMPLUS_",
    ];
    !key.is_empty()
        && !key.as_bytes()[0].is_ascii_digit()
        && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !prefixes.iter().any(|prefix| key.starts_with(prefix))
        && !matches!(
            key.as_str(),
            "PATH"
                | "PATHEXT"
                | "HOME"
                | "USERPROFILE"
                | "SHELL"
                | "COMSPEC"
                | "SYSTEMROOT"
                | "WINDIR"
                | "ENV"
                | "IFS"
                | "CLASSPATH"
                | "_JAVA_OPTIONS"
                | "ZDOTDIR"
                | "RUSTFLAGS"
                | "RUSTUP_HOME"
                | "PHPRC"
                | "MONO_ENV_OPTIONS"
                | "ERL_FLAGS"
                | "TCL_LIBRARY"
                | "TCLLIBPATH"
                | "JULIA_LOAD_PATH"
        )
}

pub(super) fn command(path: &Path) -> Result<(), &'static str> {
    let raw = path.to_str().ok_or("Use a UTF-8 command path.")?;
    if !path.is_absolute()
        || raw.starts_with("//")
        || raw.starts_with(r"\\")
        || !literal(raw)
        || path.components().any(|part| part == std::path::Component::ParentDir)
    {
        return Err("Use a local absolute command path without expansion.");
    }
    check_program(path)
}

fn check_program(path: &Path) -> Result<(), &'static str> {
    let file = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Missing command filename.")?
        .to_ascii_lowercase();
    let name = file.strip_suffix(".exe").unwrap_or(&file);
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    // Check both the requested name and the symlink target. A renamed program can still run arbitrary code.
    let launchers = "apt apt-get ash awk bash bash-static brew bun bunx busybox busybox-static cargo choco cmd \
        cmdproxy conda corepack cscript csh dash deno dnf doas docker dotnet elixir env escript expect \
        fish flatpak gawk gem gjs go guile java js julia ksh lua mise mshta nice nix nix-shell node \
        nodejs nohup npm npx nu open osascript perl php pip pip-run pipenv pipx pkexec pnpm pnpx \
        poetry powershell pwsh py pypy python python3-config pythonw rscript ruby runuser rustc rustup \
        scoop setsid sh snap su sudo tclsh tcsh timeout ts-node tsx uv uvx volta winget wscript wsl \
        xargs yarn yarnpkg yum zsh";
    if launchers.split_ascii_whitespace().any(|launcher| launcher == base)
        || [".cmd", ".bat", ".ps1", ".sh", ".py", ".js", ".mjs", ".vbs"]
            .iter()
            .any(|suffix| file.ends_with(suffix))
    {
        return Err("Select the installed agent command directly.");
    }
    Ok(())
}

pub(super) fn resolve(path: &Path) -> Result<PathBuf, &'static str> {
    let error = "Select an existing executable command.";
    let resolved = path.canonicalize().map_err(|_| error)?;
    #[cfg(windows)]
    if !matches!(resolved.components().next(), Some(std::path::Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::VerbatimDisk(_) | std::path::Prefix::Disk(_)))
        || !resolved.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    {
        return Err(error);
    }
    check_program(&resolved)?;
    let metadata = resolved.metadata().map_err(|_| error)?;
    if !metadata.is_file() {
        return Err(error);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return Err(error);
        }
    }
    Ok(resolved)
}
