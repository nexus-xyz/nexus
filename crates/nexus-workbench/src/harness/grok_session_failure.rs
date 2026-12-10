use std::path::Path;

use serde_json::Value;

pub(super) fn notice(raw: &Value, temp_dir: Option<&Path>) -> Option<String> {
    if !is_bind_error(raw) {
        return None;
    }
    let fallback;
    let path = match temp_dir {
        Some(path) => path,
        None => {
            fallback = std::env::temp_dir();
            &fallback
        }
    };
    Some(format_notice(path, free_space(path)))
}

fn is_bind_error(raw: &Value) -> bool {
    super::mcp::tool_error_message(raw)
        .is_some_and(|message| message.trim_end().ends_with("call bind_local_session() first"))
}

struct FreeSpace {
    inodes: u128,
    bytes: u128,
}

#[cfg(unix)]
fn free_space(path: &Path) -> Option<FreeSpace> {
    let stats = nix::sys::statvfs::statvfs(path).ok()?;
    Some(FreeSpace {
        inodes: u128::from(stats.files_available()),
        bytes: u128::from(stats.blocks_available()) * u128::from(stats.fragment_size()),
    })
}

#[cfg(not(unix))]
fn free_space(_path: &Path) -> Option<FreeSpace> {
    None
}

fn format_notice(path: &Path, available: Option<FreeSpace>) -> String {
    let path = path.display();
    let mut text = format!(
        "Grok could not set up its session, so its tools can't run. \
         Check that {path} has free space and inodes, then start the session again."
    );
    if let Some(FreeSpace { inodes, bytes }) = available {
        let space = format_space(bytes);
        text.push_str(&format!("\n{path}: {inodes} inodes free, {space} free"));
    }
    text
}

fn format_space(bytes: u128) -> String {
    for (scale, unit) in [
        (1_000_000_000_000, "TB"),
        (1_000_000_000, "GB"),
        (1_000_000, "MB"),
        (1_000, "kB"),
    ] {
        if bytes >= scale {
            return format!("{:.1} {unit}", bytes as f64 / scale as f64);
        }
    }
    format!("{bytes} B")
}

#[cfg(test)]
#[path = "grok_session_failure_tests.rs"]
mod tests;
