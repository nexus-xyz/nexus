//! The resource log: one [`Snapshot`] a line, every [`INTERVAL`], in `resources.jsonl` of the app's data folder.
//! Past [`MAX_LOG`] the file moves to `resources.jsonl.old`, so the log holds about the last day and never grows
//! without bound. A line is 2 to 5 KB, more with more sessions: 32 MiB holds about 12 hours, and the old file 12 more.
//!
//! The recorder runs on a thread of its own, not on the desktop app's executors: when the computer stalls, the late line and
//! its long `interval_ms` are the evidence, and a busy UI thread must not delay it.

use std::io::{BufRead as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::model::Snapshot;
use crate::sampler::Sampler;

pub const INTERVAL: Duration = Duration::from_secs(5);
pub const LOG: &str = "resources.jsonl";
pub const OLD_LOG: &str = "resources.jsonl.old";
pub const MAX_LOG: u64 = 32 * 1024 * 1024;

/// Starts the recorder for the app at `app`, writing to `dir`. Returns at once; the thread runs until the process
/// ends, or stops on the first sample that fails (on a platform without a process table).
pub fn start(dir: PathBuf, app: u32) -> std::io::Result<()> {
    std::fs::create_dir_all(&dir)?;
    std::thread::Builder::new()
        .name("nexus-resources".into())
        .spawn(move || run(&dir, app))?;
    Ok(())
}

fn run(dir: &Path, app: u32) {
    let mut sampler = Sampler::new(Some(app));
    loop {
        match sampler.sample() {
            Ok(snapshot) => {
                // The first sample has no rates: it only primes the counters.
                if snapshot.interval_ms > 0
                    && let Err(error) = append(dir, &snapshot)
                {
                    eprintln!("nexus-resources: writing the resource log: {error}");
                }
            }
            Err(error) => {
                eprintln!("nexus-resources: stopped: {error}");
                return;
            }
        }
        std::thread::sleep(INTERVAL);
    }
}

/// Appends one line, moving a full log aside first.
pub fn append(dir: &Path, snapshot: &Snapshot) -> std::io::Result<()> {
    let path = dir.join(LOG);
    if std::fs::metadata(&path).is_ok_and(|meta| meta.len() > MAX_LOG) {
        std::fs::rename(&path, dir.join(OLD_LOG))?;
    }
    let mut line = serde_json::to_string(snapshot).map_err(std::io::Error::other)?;
    line.push('\n');
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path)?;
    file.write_all(line.as_bytes())
}

/// Every snapshot in the log, oldest first. Lines that do not parse (a line cut short by a crash) are skipped.
pub fn read(dir: &Path) -> Vec<Snapshot> {
    let mut snapshots = Vec::new();
    for name in [OLD_LOG, LOG] {
        let Ok(file) = std::fs::File::open(dir.join(name)) else {
            continue;
        };
        snapshots.extend(
            std::io::BufReader::new(file)
                .lines()
                .map_while(Result::ok)
                .filter_map(|line| serde_json::from_str::<Snapshot>(&line).ok()),
        );
    }
    snapshots
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SystemUsage;

    fn snapshot(t: u64) -> Snapshot {
        Snapshot {
            t,
            interval_ms: 5000,
            app_pid: Some(1),
            system: SystemUsage::default(),
            groups: Vec::new(),
            sessions: Vec::new(),
            top: Vec::new(),
        }
    }

    fn scratch() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nexus-resources-{}-{}", std::process::id(), line!()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");
        dir
    }

    #[test]
    fn the_log_reads_back_oldest_first_across_the_rotation() {
        let dir = scratch();
        append(&dir, &snapshot(1)).expect("append");
        std::fs::rename(dir.join(LOG), dir.join(OLD_LOG)).expect("rotate");
        append(&dir, &snapshot(2)).expect("append");
        // A line a crash cut short.
        std::fs::OpenOptions::new()
            .append(true)
            .open(dir.join(LOG))
            .and_then(|mut file| file.write_all(b"{\"t\":3,"))
            .expect("partial line");
        let times: Vec<u64> = read(&dir).iter().map(|snapshot| snapshot.t).collect();
        assert_eq!(times, vec![1, 2]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_full_log_moves_aside() {
        let dir = std::env::temp_dir().join(format!("nexus-resources-full-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");
        std::fs::write(dir.join(LOG), vec![b'x'; MAX_LOG as usize + 1]).expect("full log");
        append(&dir, &snapshot(9)).expect("append");
        assert!(std::fs::metadata(dir.join(OLD_LOG)).expect("old log").len() > MAX_LOG);
        assert_eq!(read(&dir).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
