//! Files and images attached in the composer, at their old path (`nexus-desktop-ui`), with what only a computer has: the
//! Downloads folder and a terminal's shell.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{App, AppContext as _};

pub use nexus_desktop_ui::attachments::*;

/// Where the viewer's save dialog opens: the person's Downloads folder, or their home folder without one.
pub fn downloads_dir() -> PathBuf {
    dirs::download_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(std::env::temp_dir)
}

/// Ask where to save `name`, in Downloads under its own name, then write the image's `bytes` or copy the file `from`
/// there off the UI thread.
pub fn download(name: String, bytes: Option<Arc<Vec<u8>>>, from: Option<PathBuf>, cx: &mut App) {
    let picked = cx.prompt_for_new_path(&downloads_dir(), Some(&name));
    cx.spawn(async move |cx| {
        let path = match picked.await {
            Ok(Ok(Some(path))) => path,
            Ok(Ok(None)) | Err(_) => return,
            Ok(Err(error)) => {
                log::warn!("download dialog: {error}");
                return;
            }
        };
        let written = cx
            .background_spawn(async move {
                match (bytes, from) {
                    (Some(bytes), _) => std::fs::write(&path, bytes.as_slice()),
                    (None, Some(from)) => std::fs::copy(from, &path).map(|_| ()),
                    (None, None) => Ok(()),
                }
                .map_err(|error| (path, error))
            })
            .await;
        if let Err((path, error)) = written {
            log::warn!("download {}: {error}", path.display());
        }
    })
    .detach();
}

/// A path as a shell reads it: as it is when plain, else quoted (double quotes on Windows).
pub fn shell_path(path: &str, windows: bool) -> String {
    let plain = !path.is_empty()
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./\\-".contains(c));
    if plain {
        path.to_string()
    } else if windows {
        format!("\"{path}\"")
    } else {
        format!("'{}'", path.replace('\'', "'\\''"))
    }
}

/// What a terminal types for dropped paths: each ready for the shell, then a space, as Terminal.app does.
pub fn paths_for_shell(paths: &[PathBuf], windows: bool) -> String {
    let quoted: Vec<String> = paths
        .iter()
        .map(|path| shell_path(&path.to_string_lossy(), windows))
        .collect();
    format!("{} ", quoted.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_paths_are_quoted_for_a_shell() {
        assert_eq!(shell_path("/Users/d/src/app.ts", false), "/Users/d/src/app.ts");
        assert_eq!(
            shell_path("/Users/d/My Files/a.png", false),
            "'/Users/d/My Files/a.png'"
        );
        assert_eq!(shell_path("/tmp/it's here", false), "'/tmp/it'\\''s here'");
        assert_eq!(shell_path("C:\\My Files\\a.png", true), "\"C:\\My Files\\a.png\"");
        assert_eq!(
            paths_for_shell(&[PathBuf::from("/a"), PathBuf::from("/b c")], false),
            "/a '/b c' "
        );
    }
}
