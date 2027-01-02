//! The page prompts that are open now, in a file of the host's run folder. A prompt is in it before it opens and until
//! it closes, so a host that stops in between leaves its id here, and the next start closes it as expired. No agent's
//! run waits on such a prompt, so nothing else would close it.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// A session and a prompt of it.
pub(crate) type Prompt = (String, String);

pub(crate) struct Left {
    path: PathBuf,
    open: Mutex<BTreeSet<Prompt>>,
}

impl Left {
    /// The file at `path`, and the prompts that an earlier run left in it. The caller closes those, then calls
    /// [`Left::forget`].
    pub(crate) fn load(path: PathBuf) -> (Self, Vec<Prompt>) {
        let earlier = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Vec<Prompt>>(&bytes).ok())
            .unwrap_or_default();
        let left = Self {
            path,
            open: Mutex::new(BTreeSet::new()),
        };
        (left, earlier)
    }

    fn lock(&self) -> MutexGuard<'_, BTreeSet<Prompt>> {
        self.open.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Writes the prompts open now, which drops those of an earlier run.
    pub(crate) fn forget(&self) -> io::Result<()> {
        write(&self.path, &self.lock())
    }

    /// Notes `prompt` before it opens.
    pub(crate) fn add(&self, prompt: Prompt) -> io::Result<()> {
        let mut open = self.lock();
        open.insert(prompt);
        write(&self.path, &open)
    }

    /// Drops `prompt` once it closed.
    pub(crate) fn remove(&self, prompt: &Prompt) -> io::Result<()> {
        let mut open = self.lock();
        open.remove(prompt);
        write(&self.path, &open)
    }
}

fn write(path: &Path, open: &BTreeSet<Prompt>) -> io::Result<()> {
    let dir = path.parent().ok_or_else(|| io::Error::other("no folder"))?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut file, &open.iter().collect::<Vec<_>>()).map_err(io::Error::other)?;
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prompt_that_never_closed_is_left_for_the_next_start() {
        let dir = tempfile::tempdir().expect("a folder");
        let path = dir.path().join("pages.json");
        let (left, earlier) = Left::load(path.clone());
        assert!(earlier.is_empty());
        let (one, two) = (("t".to_owned(), "si_1".to_owned()), ("t".to_owned(), "si_2".to_owned()));
        left.add(one.clone()).expect("noted");
        left.add(two.clone()).expect("noted");
        left.remove(&one).expect("dropped");

        let (next, earlier) = Left::load(path.clone());
        assert_eq!(earlier, [two]);
        next.forget().expect("forgotten");
        assert!(Left::load(path).1.is_empty());
    }
}
