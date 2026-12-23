//! Capture the Linux CLI's browser request so Desktop can open it outside Bubblewrap.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;

use nix::fcntl::{OFlag, open, openat};
use nix::sys::stat::Mode;
use url::Url;

const FILE: &str = "url";
const MAX_BYTES: u64 = 8192;

pub(super) struct Request {
    dir: File,
    _folder: tempfile::TempDir,
    sent: bool,
}

impl Request {
    pub(super) fn new(env: &mut HashMap<String, String>) -> io::Result<Self> {
        // A system path keeps the helper accessible even when TMPDIR is inside a closed folder.
        let folder = tempfile::Builder::new()
            .prefix("nexus-cloud-approval-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp")?;
        let script = folder.path().join("browser");
        fs::write(
            &script,
            r#"#!/bin/sh
umask 077
[ "$#" = 1 ] && printf '%s\n' "$1" > "${0%/*}/url"
"#,
        )?;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700))?;
        let dir = File::from(open(
            folder.path(),
            OFlag::O_RDONLY | OFlag::O_CLOEXEC | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW,
            Mode::empty(),
        )?);
        env.insert("BROWSER".into(), script.to_string_lossy().into_owned());
        Ok(Self {
            dir,
            _folder: folder,
            sent: false,
        })
    }

    pub(super) fn take_link(&mut self) -> Option<String> {
        if self.sent {
            return None;
        }
        // Resolve the entry inside the original directory. Opening a FIFO must never block the approval.
        let fd = openat(
            &self.dir,
            FILE,
            OFlag::O_RDONLY | OFlag::O_CLOEXEC | OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK,
            Mode::empty(),
        )
        .ok()?;
        let file = File::from(fd);
        if !file.metadata().ok()?.is_file() {
            return None;
        }
        let mut text = String::new();
        file.take(MAX_BYTES + 1).read_to_string(&mut text).ok()?;
        if u64::try_from(text.len()).ok()? > MAX_BYTES {
            return None;
        }
        let link = text.strip_suffix('\n')?;
        if !callback_link(link) {
            return None;
        }
        self.sent = true;
        Some(link.to_owned())
    }
}

fn callback_link(link: &str) -> bool {
    if link.chars().any(|ch| ch.is_control() || ch.is_whitespace()) || !super::vetted(link) {
        return false;
    }
    let Ok(url) = Url::parse(link) else {
        return false;
    };
    if !url.host_str().is_some_and(super::approval_host) || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let mut redirects = url
        .query_pairs()
        .filter_map(|(key, value)| (key == "redirect_uri").then_some(value));
    let Some(redirect) = redirects.next().and_then(|value| Url::parse(&value).ok()) else {
        return false;
    };
    redirects.next().is_none()
        && redirect.scheme() == "http"
        && matches!(redirect.host_str(), Some("localhost" | "127.0.0.1"))
        && redirect.username().is_empty()
        && redirect.password().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://claude.com/cai/oauth/authorize?redirect_uri=http%3A%2F%2Flocalhost%3A1234%2Fcallback";

    #[test]
    fn only_the_first_valid_local_callback_is_opened() {
        let mut request = Request::new(&mut HashMap::new()).expect("browser request");
        let file = request._folder.path().join(FILE);
        for url in [
            URL.replace("claude.com", "example.com"),
            URL.replace("localhost", "example.com"),
        ] {
            fs::write(&file, format!("{url}\n")).expect("write a rejected browser request");
            assert!(request.take_link().is_none());
        }
        fs::write(&file, format!("{URL}\n")).expect("write the browser request");
        assert!(request.take_link().is_some_and(|link| link == URL));
        fs::write(&file, format!("{}\n", URL.replace("1234", "5678"))).expect("write another browser request");
        assert!(request.take_link().is_none());
    }

    #[test]
    fn ignores_link_files_that_are_symlinks_or_too_large() {
        let mut request = Request::new(&mut HashMap::new()).expect("browser request");
        let other = tempfile::NamedTempFile::new().expect("file outside the request folder");
        fs::write(other.path(), format!("{URL}\n")).expect("write an external browser request");
        let file = request._folder.path().join(FILE);
        std::os::unix::fs::symlink(other.path(), &file).expect("link to the external file");
        assert!(request.take_link().is_none());
        fs::remove_file(&file).expect("remove the symlink");
        fs::write(&file, format!("{URL}&state={}\n", "x".repeat(MAX_BYTES as usize))).expect("write a large request");
        assert!(request.take_link().is_none());
    }
}
