//! The number of the store file's layout, the copy made before it changes, and the answer to a file from a newer app.
//!
//! Desktop, its background service and the CLI can be on different versions and share one file. The file says two
//! numbers. `user_version` is its layout: how many of [`STEPS`] it has had. `store_layout.min_writer` is the lowest
//! layout an app must know to use the file. An app below it changes nothing and says so. An app at or above it
//! works on, also when the file's layout is newer than its own.
//!
//! Layout 1 is what `Store::init` makes. That set-up still runs at every open, on every layout, and an app from before
//! the numbers runs it whatever the file says. So a step must hold after it: do not only drop or rename something the
//! set-up makes.
//!
//! To change the layout, add a [`Step`] at the end of [`STEPS`]. Do not add to the set-up.

use std::fs::File;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, Transaction, TransactionBehavior, backup::Backup, config::DbConfig};

use super::sql;

/// One change to the layout. It runs once per file, in one transaction with its number, so it must not begin its own.
pub(crate) struct Step {
    /// The lowest layout an app must know to use the file after this step. A step that older apps tolerate, such as a
    /// new table, or a column with a default, says 1. A higher number stops an older app at its next open only. One
    /// that has the file open already goes on, and one from before layout 1 never looks: such a step must also make
    /// their writes fail.
    pub min_writer: i64,
    /// The step only adds something of its own, such as a new table, so it can be undone without a copy. The file gets
    /// none for it. If it fails, for example on a full disk, the store works on without it, and the next open tries again:
    /// whoever reads what it adds must do without.
    pub only_adds: bool,
    pub run: fn(&Connection) -> rusqlite::Result<()>,
}

/// The changes since layout 1, oldest first: the first one makes layout 2. Released steps never change or move.
pub(crate) const STEPS: &[Step] = &[
    super::person::STEP,
    super::schedule_person::STEP,
    super::plan_back::STEP,
    super::browser_sites::STEP,
    super::incognito::STEP,
];

const FIRST: i64 = 1;
/// The copies kept beside the file.
const COPIES: usize = 2;
/// What a copy must leave free on the disk, for the step itself and for everything else that writes there.
const SPARE: u64 = 256 * 1024 * 1024;

/// Why a store did not open.
#[derive(Debug)]
pub(crate) enum OpenError {
    /// The file holds sessions that this app may not or could not bring to its layout. They are as they were, so
    /// nothing may stand in for the file: work would go to a store that the person's sessions are not in.
    Refused(String),
    Failed(String),
}

impl From<String> for OpenError {
    fn from(error: String) -> Self {
        OpenError::Failed(error)
    }
}

impl From<OpenError> for String {
    fn from(error: OpenError) -> Self {
        error.to_string()
    }
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (OpenError::Refused(error) | OpenError::Failed(error)) = self;
        f.write_str(error)
    }
}

type Result<T> = std::result::Result<T, OpenError>;

fn refused(error: impl std::fmt::Display) -> OpenError {
    OpenError::Refused(format!(
        "Nexus could not update the file with your sessions, and left it as it was: {error}"
    ))
}

const fn newest(steps: &[Step]) -> i64 {
    FIRST + steps.len() as i64
}

/// The steps that a file at layout `now` has not had.
fn missing(steps: &[Step], now: i64) -> &[Step] {
    let had = usize::try_from(now.max(FIRST) - FIRST).unwrap_or_default();
    steps.get(had..).unwrap_or_default()
}

fn layout(db: &Connection) -> Result<i64> {
    Ok(db
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(sql)?)
}

/// Whether an app that knows `steps` may use the file. Asked before anything is written.
pub(crate) fn admit(db: &Connection, steps: &[Step]) -> Result<()> {
    if layout(db)? <= newest(steps) {
        return Ok(());
    }
    let min_writer: i64 = db
        .query_row("select min_writer from store_layout", [], |row| row.get(0))
        .map_err(sql)?;
    if min_writer <= newest(steps) {
        return Ok(());
    }
    // The last connection to close moves the write-ahead log into the file. That is the newer app's to do.
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)
        .map_err(sql)?;
    Err(OpenError::Refused(
        "A newer version of Nexus saved your sessions in a way this version cannot read. Nothing was changed. Update \
         Nexus to open them."
            .into(),
    ))
}

/// Before the set-up: refuses a file from a newer app, and copies one that a step will change. The lock it returns
/// holds back every other app that would update the same file; keep it until [`finish`] is done. A file at `steps`'
/// layout, or one whose missing steps only add, costs one read of its header. `file` is None for a store in memory.
pub(crate) fn prepare(db: &Connection, file: Option<&Path>, steps: &[Step]) -> Result<Option<File>> {
    admit(db, steps)?;
    // Steps that only add need neither: each one's transaction lets it run once.
    let light = |now| now >= FIRST && missing(steps, now).iter().all(|step| step.only_adds);
    let Some(file) = file.filter(|_| layout(db).is_ok_and(|now| !light(now))) else {
        return Ok(None);
    };
    let path = beside(file, ".update-lock");
    crate::private_fs::restrict_file(&path).map_err(refused)?;
    let lock = File::open(&path).map_err(refused)?;
    match lock.lock() {
        // A disk without file locks: the steps still run once each, by their transactions.
        Err(error) if error.kind() == std::io::ErrorKind::Unsupported => {}
        locked => locked.map_err(refused)?,
    }
    // Another app may have updated the file while this one waited.
    admit(db, steps)?;
    let changes = missing(steps, layout(db)?).iter().any(|step| !step.only_adds);
    let holds_something: bool = db
        .query_row("select exists (select 1 from sqlite_master)", [], |row| row.get(0))
        .map_err(sql)?;
    if changes && holds_something {
        copy(db, file, newest(steps), nexus_resources::disk::free_bytes)?;
    }
    Ok(Some(lock))
}

/// After the set-up: runs the steps this file has not had. One that fails leaves the file at the step before it, and
/// the store does not open, unless the step only adds.
pub(crate) fn finish(db: &Connection, steps: &[Step]) -> Result<()> {
    if layout(db)? >= newest(steps) {
        return Ok(());
    }
    let first = Step {
        min_writer: FIRST,
        only_adds: false,
        run: |_| Ok(()),
    };
    for (step, makes) in std::iter::once(&first).chain(steps).zip(FIRST..) {
        match take(db, step, makes) {
            Err(error) if step.only_adds => {
                eprintln!("nexus-workbench: layout {makes} of the sessions' file waits for the next start: {error}");
                return Ok(());
            }
            taken => taken.map_err(refused)?,
        }
    }
    Ok(())
}

/// Runs `step`, which makes layout `makes`, unless the file has it.
fn take(db: &Connection, step: &Step, makes: i64) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(db, TransactionBehavior::Immediate)?;
    // Read in the transaction: the file may have moved on, and its number never goes down.
    let now: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if now >= makes {
        return Ok(());
    }
    (step.run)(&tx)?;
    tx.execute_batch(&format!(
        "create table if not exists store_layout (
           id integer primary key check (id = 1),
           min_writer integer not null
         );
         insert into store_layout (id, min_writer) values (1, {})
           on conflict (id) do update set min_writer = max(min_writer, excluded.min_writer);
         pragma user_version = {makes};",
        step.min_writer
    ))?;
    tx.commit()
}

/// Copies the whole file, what its write-ahead log holds included, to `<file>.before-layout-<n>-<ms>`, then removes
/// all but the last [`COPIES`]. SQLite copies page by page from one snapshot, so other apps read and write meanwhile
/// (`vacuum into` would renumber rows). The copy gets its name only when it is whole.
fn copy(db: &Connection, file: &Path, makes: i64, free: impl Fn(&Path) -> Option<u64>) -> Result<()> {
    let bytes = |name| db.pragma_query_value(None, name, |row| row.get::<_, i64>(0));
    let size = (bytes("page_count").map_err(sql)? * bytes("page_size").map_err(sql)?) as u64;
    let folder = folder(file);
    // One that an app which stopped halfway left. The caller holds the lock, so nobody writes it now.
    let partial = beside(file, ".copy-partial");
    let clear = || {
        for left in [partial.clone(), beside(&partial, "-journal"), beside(&partial, "-wal")] {
            let _ = std::fs::remove_file(left);
        }
    };
    clear();
    // Without room, the sessions stay as they are: a step without a copy could not be undone, and a full disk would
    // stop the agents that run now.
    if let Some(free) = free(folder)
        && free < size + SPARE
    {
        let gb = |bytes: u64| bytes as f64 / 1e9;
        return Err(OpenError::Refused(format!(
            "Nexus copies your sessions before it updates their file. That needs {:.1} GB free on this disk, and {:.1} \
             GB is free. Nothing was changed. Free up space, then open Nexus again.",
            gb(size + SPARE),
            gb(free)
        )));
    }
    let written = (|| {
        crate::private_fs::restrict_file(&partial).map_err(sql)?;
        let mut to = Connection::open(&partial).map_err(sql)?;
        Backup::new(db, &mut to)
            .and_then(|backup| backup.run_to_completion(i32::MAX, std::time::Duration::from_millis(50), None))
            .map_err(sql)?;
        // An incognito session keeps nothing: not in a copy either. Without its deletion there is no copy, and no step.
        super::incognito::clean_copy(&to).map_err(sql)?;
        to.close().map_err(|(_, error)| sql(error))?;
        let name = beside(file, &format!(".before-layout-{makes}-{}", crate::now_ms()));
        std::fs::rename(&partial, &name).map_err(sql)?;
        // The new name must be on the disk before the file changes.
        #[cfg(unix)]
        File::open(folder).and_then(|folder| folder.sync_all()).map_err(sql)?;
        Ok(name)
    })();
    let new = written.map_err(|error: String| {
        clear();
        refused(error)
    })?;
    // The new copy stays whatever the clock says.
    let mut earlier = copies(file).map_err(refused)?;
    earlier.retain(|copy| *copy != new);
    for old in earlier.iter().rev().skip(COPIES - 1) {
        if let Err(error) = std::fs::remove_file(old) {
            eprintln!("nexus-workbench: an old copy of the sessions stays: {error}");
        }
    }
    Ok(())
}

/// The copies beside `file`, oldest first. Only names that [`copy`] gives: nothing else is ever removed.
fn copies(file: &Path) -> std::io::Result<Vec<PathBuf>> {
    let prefix = beside(file, ".before-layout-");
    let prefix = prefix.file_name().unwrap_or_default().to_string_lossy();
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder(file))? {
        let entry = entry?;
        let made = entry
            .file_name()
            .to_str()
            .and_then(|name| name.strip_prefix(&*prefix)?.split_once('-'))
            .and_then(|(layout, at)| Some((at.parse::<u64>().ok()?, layout.parse::<u64>().ok()?)));
        if let Some(made) = made {
            found.push((made, entry.path()));
        }
    }
    found.sort();
    Ok(found.into_iter().map(|(_, path)| path).collect())
}

fn folder(file: &Path) -> &Path {
    file.parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn beside(file: &Path, suffix: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
