//! Absolute paths for unit tests that read the same on every system.

/// `path`, written from `/`, as an absolute path of this system: `/home/a` stays as it is on Unix and is `C:\home\a`
/// on Windows, where a path from `/` has no drive and is not absolute.
pub(crate) fn abs(path: &str) -> String {
    if cfg!(windows) {
        format!("C:{}", path.replace('/', "\\"))
    } else {
        path.to_string()
    }
}
