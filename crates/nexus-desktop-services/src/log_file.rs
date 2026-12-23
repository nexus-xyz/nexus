//! The app's log lines kept on disk, so a bug can be read after it happened: a GUI build's stderr goes nowhere.
//! One file, `desktop.log`, and the one before it, `desktop.1.log`: when the file passes [`MAX_BYTES`], it becomes the
//! old one and a new file starts. Secret shapes are redacted before a line reaches the disk ([`crate::redact`]).

use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// The most bytes `desktop.log` takes before it rotates: with the rotated file, the logs never pass twice this.
pub(crate) const MAX_BYTES: u64 = 5 * 1024 * 1024;

pub(crate) const NAME: &str = "desktop.log";
const OLD_NAME: &str = "desktop.1.log";

pub(crate) struct LogFile {
    path: PathBuf,
    file: File,
    written: u64,
    max: u64,
}

impl LogFile {
    /// `desktop.log` in `dir`, made when missing. A file already over `max` rotates first.
    pub(crate) fn open(dir: &Path, max: u64) -> std::io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join(NAME);
        let written = std::fs::metadata(&path).map_or(0, |meta| meta.len());
        let mut log = Self {
            file: append(&path)?,
            path,
            written,
            max,
        };
        if log.written >= max {
            log.rotate()?;
        }
        Ok(log)
    }

    /// Where the file is, for the start's line.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// `line`, redacted, at the end of the file. A write that would pass the bound rotates first.
    pub(crate) fn write(&mut self, line: &str) {
        let line = crate::redact::redact_shapes(line);
        if self.written > 0 && self.written + line.len() as u64 > self.max && self.rotate().is_err() {
            return;
        }
        if self.file.write_all(line.as_bytes()).is_ok() {
            self.written += line.len() as u64;
        }
    }

    pub(crate) fn flush(&mut self) {
        let _ = self.file.flush();
    }

    fn rotate(&mut self) -> std::io::Result<()> {
        let old = self.path.with_file_name(OLD_NAME);
        // Windows refuses to rename onto an existing file: the old one goes first. Rust opens files with delete
        // sharing, so the open handle does not stop the move.
        let _ = std::fs::remove_file(&old);
        std::fs::rename(&self.path, &old)?;
        self.file = append(&self.path)?;
        self.written = 0;
        Ok(())
    }
}

fn append(path: &Path) -> std::io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(dir: &Path, name: &str) -> String {
        std::fs::read_to_string(dir.join(name)).unwrap_or_default()
    }

    #[test]
    fn the_file_rotates_once_past_its_bound_and_keeps_one_old_file() {
        let dir = tempfile::tempdir().expect("temporary folder");
        let mut log = LogFile::open(dir.path(), 20).expect("opened");
        log.write("first line\n");
        log.write("second line\n");
        log.write("third line\n");
        log.flush();
        assert_eq!(read(dir.path(), NAME), "third line\n");
        assert_eq!(read(dir.path(), OLD_NAME), "second line\n");
        assert!(
            !read(dir.path(), OLD_NAME).contains("first"),
            "only one old file is kept"
        );
    }

    #[test]
    fn a_file_already_past_its_bound_rotates_at_start() {
        let dir = tempfile::tempdir().expect("temporary folder");
        std::fs::write(dir.path().join(NAME), "x".repeat(30)).expect("an old log");
        let mut log = LogFile::open(dir.path(), 20).expect("opened");
        log.write("new\n");
        log.flush();
        assert_eq!(read(dir.path(), NAME), "new\n");
        assert_eq!(read(dir.path(), OLD_NAME).len(), 30);
    }

    #[test]
    fn a_secret_in_a_line_never_reaches_the_disk() {
        let dir = tempfile::tempdir().expect("temporary folder");
        let mut log = LogFile::open(dir.path(), MAX_BYTES).expect("opened");
        // Built at run time: no credential-shaped literal in the source.
        let secret = ["sk", "-", &"a1".repeat(16)].concat();
        log.write(&format!("signed in with {secret}\n"));
        log.flush();
        let kept = read(dir.path(), NAME);
        assert!(kept.starts_with("signed in with"), "{kept}");
        assert!(!kept.contains(&secret), "{kept}");
    }
}
