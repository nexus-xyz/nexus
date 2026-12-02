use std::io;
use std::path::Path;

use nexus_agent_memory::{Entry, NativeEntry, Repository, Scope, markdown};

use super::{lock, marked, read as read_file, write as write_file};

const INSTRUCTIONS: &str = "AGENTS.md";

pub(crate) fn read(home: &Path, _repo: &Path) -> io::Result<Vec<NativeEntry>> {
    let mut entries = Vec::new();
    if let Some(text) = read_file(&home.join(INSTRUCTIONS))? {
        entries.push(NativeEntry {
            scope: Scope::Personal,
            file: INSTRUCTIONS.into(),
            name: None,
            description: None,
            text: marked::without(&text, |_| true),
        });
    }
    // Codex keeps versioned memory directories. Import the latest handbook present.
    for file in ["memories_v2/MEMORY.md", "memories/MEMORY.md"] {
        if let Some(text) = read_file(&home.join(file))? {
            entries.push(NativeEntry {
                scope: Scope::Personal,
                file: file.into(),
                name: None,
                description: None,
                text,
            });
            break;
        }
    }
    Ok(entries)
}

pub(crate) fn write(home: &Path, cwd: &Path, entries: &[Entry]) -> io::Result<()> {
    let _lock = lock(home)?;
    let path = home.join(INSTRUCTIONS);
    let old = read_file(&path)?.unwrap_or_default();
    if entries.is_empty() && old.is_empty() {
        return Ok(());
    }
    let (personal, repository): (Vec<_>, Vec<_>) = entries
        .iter()
        .cloned()
        .partition(|entry| entry.scope == Scope::Personal);
    // The earlier single block is replaced on the next export. The local store retains its entries.
    let old = marked::without(&old, |key| key.is_empty());
    let mut output = marked::replace(&old, "personal", &markdown(&personal));
    if let Some(repo) = Repository::discover(cwd) {
        let key = format!("repository-{}", repo.fingerprint());
        output = marked::replace(&output, &key, &markdown(&repository));
    }
    write_file(&path, &output)
}
