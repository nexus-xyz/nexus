//! Lists, searches, reads and writes the files of a session's folder.

use std::collections::HashSet;
use std::fs::{File, Metadata};
use std::io::{ErrorKind, Read as _, Seek as _, SeekFrom, Write as _};
use std::ops::Range;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nexus_protocol::wire::Bytes;
use nexus_protocol::workspace::{
    BaseHash, Encoding, EntryKind, FileEntry, FileMatch, ListSessionFilesAnswer, ReadSessionFileAnswer, SearchBy,
    SearchSessionFilesAnswer, SearchSessionFilesArgs, TextRange, WriteSessionFileAnswer, WriteSessionFileArgs,
};
use sha2::{Digest as _, Sha256};

use super::path::{Inside, is_git, join, resolve};
use super::{Found, Problem, listing, page};
use crate::{git, output_files, output_media};

/// How long git may take to say which names it ignores. Past it, none is marked.
const IGNORED_FOR: Duration = Duration::from_secs(5);
/// How long one page of a search by text may take. The next page goes on from there.
const SEARCH_FOR: Duration = Duration::from_secs(5);
/// A search by text skips a file larger than this.
const SEARCHED_FILE: u64 = 16 * 1024 * 1024;
/// Git takes a file for binary when a NUL is in its first bytes. So does a search by text.
const BINARY_PROBE: usize = 8000;
/// The most characters of a line in a search by text, and how many of them come before the match in a longer line.
const LINE: usize = 400;
const BEFORE_MATCH: usize = 80;
/// The hash of a file from this size on is kept, so the pages of one large file do not each read all of it.
const KEEP_HASH_FROM: u64 = 4 * 1024 * 1024;

pub(super) fn hex(digest: impl AsRef<[u8]>) -> String {
    digest.as_ref().iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(super) fn unreadable(path: &str, error: &std::io::Error) -> Problem {
    match error.kind() {
        // A name after a file, such as `a.rs/b`, is nowhere either.
        ErrorKind::NotFound | ErrorKind::NotADirectory => Problem::no_file(path),
        ErrorKind::PermissionDenied => {
            Problem::argument("path", format!("This computer does not let Nexus open {path}."))
        }
        ErrorKind::InvalidFilename => Problem::no_such_name(),
        _ => Problem::failed(format!("Could not open {path}: {error}")),
    }
}

fn metadata(full: &Path, path: &str) -> Found<Metadata> {
    std::fs::metadata(full).map_err(|error| unreadable(path, &error))
}

/// The folder at `path`.
fn folder(root: &Path, path: &str) -> Found<Inside> {
    let place = resolve(root, path)?;
    match metadata(&place.full, path)?.is_dir() {
        true => Ok(place),
        false => Err(Problem::argument("path", format!("{path} is not a folder."))),
    }
}

fn kind_of(file: std::fs::FileType) -> EntryKind {
    if file.is_symlink() {
        EntryKind::Link
    } else if file.is_dir() {
        EntryKind::Folder
    } else {
        EntryKind::File
    }
}

/// Which of `names` in `dir` git ignores. None of them, outside a repository.
fn ignored<'a>(dir: &Path, names: impl IntoIterator<Item = &'a str>) -> HashSet<String> {
    // `./` keeps a name that starts with `:` from being more than a name.
    let input: String = names.into_iter().map(|name| format!("./{name}\0")).collect();
    if input.is_empty() || !git::in_repo(dir) {
        return HashSet::new();
    }
    let deadline = Instant::now() + IGNORED_FOR;
    let args = ["check-ignore", "--stdin", "-z"];
    let Ok(out) = git::run_until(dir, &args, &[], Some(input.into_bytes()), deadline) else {
        return HashSet::new();
    };
    let names = out.stdout.split('\0').filter_map(|name| name.strip_prefix("./"));
    names.map(str::to_owned).collect()
}

/// The entries of the folder `path`, by name.
pub(super) fn list(root: &Path, path: &str, cursor: Option<&str>, size: usize) -> Found<ListSessionFilesAnswer> {
    let folder = folder(root, path)?;
    let read = std::fs::read_dir(&folder.full).map_err(|error| unreadable(path, &error))?;
    let mut names: Vec<(String, EntryKind)> = read
        .flatten()
        .filter_map(|entry| {
            let kind = kind_of(entry.file_type().ok()?);
            Some((entry.file_name().to_string_lossy().into_owned(), kind))
        })
        .filter(|(name, _)| !is_git(name))
        .collect();
    names.sort_by(|a, b| a.0.cmp(&b.0));
    let (names, next) = page(names, cursor, size, |(name, _)| name);
    let ignored = ignored(&folder.full, names.iter().map(|(name, _)| name.as_str()));
    let entries = names.into_iter().map(|(name, kind)| {
        let size = (kind == EntryKind::File)
            .then(|| std::fs::symlink_metadata(folder.full.join(&name)).ok())
            .flatten();
        FileEntry {
            path: join(&folder.relative, &name),
            ignored: ignored.contains(&name),
            size: size.map(|file| Bytes(file.len())),
            name,
            kind,
        }
    });
    Ok(ListSessionFilesAnswer {
        entries: entries.collect(),
        next,
    })
}

/// Every file below the folder `path`, by path, and the folders that this does not go into.
pub(super) fn list_below(root: &Path, path: &str, cursor: Option<&str>, size: usize) -> Found<ListSessionFilesAnswer> {
    let folder = folder(root, path)?;
    let key = (root.to_path_buf(), folder.relative.clone());
    let kept = cursor.and_then(|_| listing::kept(&key));
    let all = match kept {
        Some(all) => all,
        None => Arc::new(outermost(below(&folder)?)),
    };
    let from = cursor.map_or(0, |cursor| all.partition_point(|it| it.path.as_str() <= cursor));
    let found = all.iter().skip(from).filter_map(|it| {
        // What is gone from the disk and not yet from git is no file.
        let kind = kind_of(root.join(&it.path).symlink_metadata().ok()?.file_type());
        Some(FileEntry {
            name: it.path.rsplit('/').next().unwrap_or_default().to_owned(),
            path: it.path.clone(),
            kind,
            size: None,
            ignored: it.ignored,
        })
    });
    let (entries, next) = page(found, None, size, |entry| &entry.path);
    if next.is_some() {
        listing::keep(key, all);
    }
    Ok(ListSessionFilesAnswer { entries, next })
}

/// `all` without what is in a folder that is there itself: git names some of what is in an ignored folder too.
fn outermost(mut all: Vec<Candidate>) -> Vec<Candidate> {
    let folders: HashSet<String> = all.iter().filter(|it| it.folder).map(|it| it.path.clone()).collect();
    all.retain(|it| {
        !it.path
            .match_indices('/')
            .any(|(at, _)| folders.contains(&it.path[..at]))
    });
    all
}

/// A file below a folder, or a folder that git does not go into.
pub(super) struct Candidate {
    /// From the session's folder.
    pub(super) path: String,
    pub(super) ignored: bool,
    /// Git tracks it. Outside a repository nothing is.
    pub(super) tracked: bool,
    folder: bool,
}

/// The files a search in `folder` looks at, by path. What is in a folder that git ignores as a whole, such as
/// `node_modules`, is left out: a search inside it names it.
fn candidates(folder: &Inside) -> Found<Vec<Candidate>> {
    let mut files = below(folder)?;
    files.retain(|file| !file.folder);
    Ok(files)
}

/// [`candidates`] in the folder `path` of `root`, with paths from `root`.
pub(super) fn files_in(root: &Path, path: &str) -> Found<Vec<Candidate>> {
    candidates(&folder(root, path)?)
}

/// What is below `folder`, by path.
fn below(folder: &Inside) -> Found<Vec<Candidate>> {
    let dir = &folder.full;
    let mut files = Vec::new();
    let inside_ignored =
        git::in_repo(dir) && !folder.relative.is_empty() && git::git(dir, &["check-ignore", "--quiet", "."]).is_ok();
    if git::in_repo(dir) && !inside_ignored {
        let mut add = |args: &[&str], ignored: bool, tracked: bool| -> Found<()> {
            let mut all = vec!["ls-files", "-z", "--exclude-standard"];
            all.extend(args);
            let listed = git::git(dir, &all);
            let listed = listed.map_err(Problem::failed)?;
            files.extend(
                listed
                    .split('\0')
                    // `./` is the folder itself, when all in it is ignored.
                    .filter(|name| !name.is_empty() && *name != "./")
                    .map(|name| Candidate {
                        path: join(&folder.relative, name.trim_end_matches('/')),
                        ignored,
                        tracked,
                        // An ignored folder, or another repository.
                        folder: name.ends_with('/'),
                    }),
            );
            Ok(())
        };
        add(&["--cached"], false, true)?;
        add(&["--others"], false, false)?;
        add(&["--others", "--ignored", "--directory"], true, false)?;
    } else {
        files.extend(crate::files::walk(dir).into_iter().map(|name| Candidate {
            path: join(&folder.relative, &name),
            ignored: inside_ignored,
            tracked: false,
            folder: false,
        }));
    }
    // Stable: of the same path listed twice, the tracked one stays.
    files.sort_by(|a, b| a.path.cmp(&b.path));
    // A file with a merge conflict is listed once for each side.
    files.dedup_by(|a, b| a.path == b.path);
    Ok(files)
}

/// Files whose path holds `query`, or the lines that do.
pub(super) fn search(root: &Path, args: &SearchSessionFilesArgs, size: usize) -> Found<SearchSessionFilesAnswer> {
    let folder = folder(root, &args.path)?;
    match &args.by {
        SearchBy::Name => {
            let folded = |text: &str| match args.case_sensitive {
                true => text.to_owned(),
                false => text.to_lowercase(),
            };
            let query = folded(&args.query);
            // What is gone from the disk and not yet from git is no file.
            let named = candidates(&folder)?
                .into_iter()
                .filter(|file| folded(&file.path).contains(&query) && root.join(&file.path).symlink_metadata().is_ok());
            let (files, next) = page(named, args.cursor.as_deref(), size, |file| &file.path);
            let matches = files.into_iter().map(|file| FileMatch {
                path: file.path,
                line: None,
                text: None,
                column: None,
                mark: None,
                ignored: file.ignored,
            });
            Ok(SearchSessionFilesAnswer {
                matches: matches.collect(),
                next,
            })
        }
        SearchBy::Text => search_text(root, &folder, args, size),
        SearchBy::Other(by) => Err(Problem::argument(
            "by",
            format!("A search looks at name or text, not {by}."),
        )),
    }
}

/// A place in a search by text: after this line of this file.
fn text_cursor(cursor: &str) -> Found<(&str, u32)> {
    let parts = cursor.split_once(':');
    parts
        .and_then(|(line, path)| Some((path, line.parse().ok()?)))
        .ok_or_else(|| Problem::argument("cursor", "cursor is not the next of a page."))
}

fn search_text(
    root: &Path,
    folder: &Inside,
    args: &SearchSessionFilesArgs,
    size: usize,
) -> Found<SearchSessionFilesAnswer> {
    if args.query.is_empty() {
        return Err(Problem::argument("query", "A search by text needs a text."));
    }
    let after = args.cursor.as_deref().map(text_cursor).transpose()?;
    let found = regex::bytes::RegexBuilder::new(&regex::escape(&args.query))
        .case_insensitive(!args.case_sensitive)
        .build()
        .map_err(|_| Problem::argument("query", "The text is too long."))?;
    let until = Instant::now() + SEARCH_FOR;
    let mut matches: Vec<FileMatch> = Vec::new();
    for file in candidates(folder)? {
        let from = match after {
            Some((path, _)) if file.path.as_str() < path => continue,
            Some((path, line)) if file.path == path => line,
            _ => 0,
        };
        if Instant::now() > until {
            // Before this file, whatever its first match is.
            return Ok(SearchSessionFilesAnswer {
                matches,
                next: Some(format!("{from}:{}", file.path)),
            });
        }
        let Some(bytes) = searched(&root.join(&file.path)) else {
            continue;
        };
        for (line, shown) in lines_with(&found, &bytes) {
            if line <= from {
                continue;
            }
            if matches.len() == size {
                let last = matches.last();
                let next = last.map(|last| format!("{}:{}", last.line.unwrap_or_default(), last.path));
                return Ok(SearchSessionFilesAnswer { matches, next });
            }
            matches.push(FileMatch {
                path: file.path.clone(),
                line: Some(line),
                text: Some(shown.text),
                column: Some(shown.column),
                mark: Some(shown.mark),
                ignored: file.ignored,
            });
        }
    }
    Ok(SearchSessionFilesAnswer { matches, next: None })
}

/// The bytes of a file that a search by text reads. None: a link, a binary file, or a very large one.
fn searched(path: &Path) -> Option<Vec<u8>> {
    let file = path.symlink_metadata().ok()?;
    if !file.is_file() || file.len() > SEARCHED_FILE {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let probe = &bytes[..bytes.len().min(BINARY_PROBE)];
    (!probe.contains(&0)).then_some(bytes)
}

/// Each line of `bytes` that holds what `found` finds, with its number.
fn lines_with<'a>(found: &'a regex::bytes::Regex, bytes: &'a [u8]) -> impl Iterator<Item = (u32, Shown)> + 'a {
    let mut at = 0;
    let mut line = 1;
    std::iter::from_fn(move || {
        let hit = found.find_at(bytes, at)?;
        line += count_lines(&bytes[at..hit.start()]);
        let start = bytes[..hit.start()]
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map_or(0, |end| end + 1);
        let end = bytes[hit.start()..].iter().position(|byte| *byte == b'\n');
        let end = end.map_or(bytes.len(), |end| hit.start() + end);
        let answer = (line, shown(&bytes[start..end], hit.start() - start..hit.end() - start));
        // The next line, or past the end: then there is no more to find.
        at = (end + 1).min(bytes.len());
        line += u32::from(end < bytes.len());
        Some(answer)
    })
    .fuse()
}

fn count_lines(bytes: &[u8]) -> u32 {
    u32::try_from(bytes.iter().filter(|byte| **byte == b'\n').count()).unwrap_or(u32::MAX)
}

/// A line as a match shows it.
struct Shown {
    text: String,
    column: u32,
    mark: TextRange,
}

fn units(text: impl Iterator<Item = char>) -> u32 {
    u32::try_from(text.map(char::len_utf16).sum::<usize>()).unwrap_or(u32::MAX)
}

/// The line whose match is the bytes `hit`. A long one is shown from a little before the match.
fn shown(line: &[u8], hit: Range<usize>) -> Shown {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    let (start, end) = (hit.start.min(line.len()), hit.end.min(line.len()));
    let before = String::from_utf8_lossy(&line[..start]);
    let skipped = match line.len() <= LINE {
        true => 0,
        false => before.chars().count().saturating_sub(BEFORE_MATCH),
    };
    let text: String = String::from_utf8_lossy(line).chars().skip(skipped).take(LINE).collect();
    let start_shown = units(before.chars().skip(skipped));
    let length = units(String::from_utf8_lossy(&line[start..end]).chars());
    Shown {
        column: units(before.chars()).saturating_add(1),
        mark: TextRange {
            start: start_shown,
            length: length.min(units(text.chars()).saturating_sub(start_shown)),
        },
        text,
    }
}

/// The hash of the last large file read, with what tells that the file is still the same.
static LAST_HASH: Mutex<Option<(std::path::PathBuf, u64, SystemTime, String)>> = Mutex::new(None);

/// A file's hash and size. The size is that of the bytes hashed, for the file can grow meanwhile.
pub(super) fn hashed(file: &mut File) -> std::io::Result<(String, u64)> {
    let mut hash = Sha256::new();
    let mut chunk = vec![0u8; 256 * 1024];
    let mut size = 0;
    loop {
        match file.read(&mut chunk) {
            Ok(0) => return Ok((hex(hash.finalize()), size)),
            Ok(read) => {
                hash.update(&chunk[..read]);
                size += read as u64;
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

/// What a file is by its name.
fn media_type(path: &Path) -> Option<String> {
    let office = || {
        let kind = match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "docx" => "wordprocessingml.document",
            "xlsx" => "spreadsheetml.sheet",
            "pptx" => "presentationml.presentation",
            _ => return None,
        };
        Some(format!("application/vnd.openxmlformats-officedocument.{kind}"))
    };
    let known = output_files::named_media_type(path).or_else(|| output_media::media_type(path));
    known.map(str::to_owned).or_else(office)
}

/// At most `length` bytes of the file `path` from byte `offset`.
pub(super) fn read(root: &Path, path: &str, offset: u64, length: usize) -> Found<ReadSessionFileAnswer> {
    read_at(&resolve(root, path)?.full, path, offset, length)
}

/// [`read`] of a file that an answer names, wherever it is on this computer.
pub(super) fn read_output(root: &Path, path: &str, offset: u64, length: usize) -> Found<ReadSessionFileAnswer> {
    let full = output_files::resolve(root, path).map_err(|reason| match output_files::is_missing(&reason) {
        true => Problem::no_file(path),
        false => Problem::argument("path", reason),
    })?;
    read_at(&full, path, offset, length)
}

fn read_at(full: &Path, path: &str, offset: u64, length: usize) -> Found<ReadSessionFileAnswer> {
    let known = metadata(full, path)?;
    if !known.is_file() {
        return Err(Problem::argument("path", format!("{path} is not a file.")));
    }
    let failed = |error: std::io::Error| unreadable(path, &error);
    let mut file = File::open(full).map_err(failed)?;
    let modified = known.modified().ok().filter(|_| known.len() >= KEEP_HASH_FROM);
    let kept = modified.and_then(|modified| {
        let last = LAST_HASH.lock().ok()?;
        let (of, size, at, hash) = last.as_ref()?;
        (*of == full && *size == known.len() && *at == modified).then(|| (hash.clone(), *size))
    });
    let (sha256, size) = match kept {
        Some(kept) => kept,
        None => {
            let (hash, size) = hashed(&mut file).map_err(failed)?;
            if let Some(modified) = modified
                && size == known.len()
                && let Ok(mut last) = LAST_HASH.lock()
            {
                *last = Some((full.to_path_buf(), size, modified, hash.clone()));
            }
            (hash, size)
        }
    };
    let start = offset.min(size);
    file.seek(SeekFrom::Start(start)).map_err(failed)?;
    let mut range = Vec::new();
    let length = (size - start).min(length as u64);
    file.take(length).read_to_end(&mut range).map_err(failed)?;
    let ends = start + range.len() as u64 >= size;
    let whole = match std::str::from_utf8(&range) {
        Ok(_) => Some(range.len()),
        // The range ends inside a character: it stops before it.
        Err(error) if error.error_len().is_none() && error.valid_up_to() > 0 && !ends => Some(error.valid_up_to()),
        Err(_) => None,
    };
    let (content, encoding) = match whole {
        Some(whole) => {
            range.truncate(whole);
            (String::from_utf8_lossy(&range).into_owned(), Encoding::Utf8)
        }
        None => (STANDARD.encode(&range), Encoding::Base64),
    };
    let next = start + range.len() as u64;
    Ok(ReadSessionFileAnswer {
        content,
        encoding,
        size: Bytes(size),
        sha256,
        // A file that got shorter while it was read ends here.
        next_offset: (next < size && !range.is_empty()).then_some(Bytes(next)),
        media_type: media_type(full),
    })
}

/// The place that a write means. None is inside `.git`.
fn writable(root: &Path, path: &str) -> Found<Inside> {
    let place = resolve(root, path)?;
    match place.in_git() {
        true => Err(Problem::of("path_protected", "path", format!("{path} is inside .git."))),
        false => Ok(place),
    }
}

/// Writes the whole file from the content of the call.
pub(super) fn write(root: &Path, args: &WriteSessionFileArgs, most: u32) -> Found<WriteSessionFileAnswer> {
    writable(root, &args.path)?;
    let content = match &args.encoding {
        Encoding::Utf8 => args.content.as_bytes().to_vec(),
        Encoding::Base64 => STANDARD
            .decode(&args.content)
            .map_err(|_| Problem::argument("content", "content is not base64."))?,
        Encoding::Other(name) => {
            let message = format!("content is utf8 or base64, not {name}.");
            return Err(Problem::argument("encoding", message));
        }
    };
    if content.len() > most as usize {
        let message = format!("A write holds at most {most} bytes.");
        return Err(Problem::of("file_too_large", "content", message));
    }
    write_bytes(root, &args.path, &content, &args.base_sha256)
}

/// Writes the whole file, while it still has the hash the app read. The new content goes to a file beside it, which
/// then takes its name, so a write that fails leaves the old file whole.
pub(super) fn write_bytes(root: &Path, path: &str, content: &[u8], base: &BaseHash) -> Found<WriteSessionFileAnswer> {
    let place = writable(root, path)?;
    let failed = |error: std::io::Error| match error.kind() {
        // A name on the way is a file, or this computer does not let Nexus write there.
        ErrorKind::NotADirectory | ErrorKind::AlreadyExists | ErrorKind::PermissionDenied => {
            Problem::argument("path", format!("Could not write {path}: {error}"))
        }
        ErrorKind::InvalidFilename => Problem::no_such_name(),
        _ => Problem::failed(format!("Could not write {path}: {error}")),
    };
    let (Some(folder), false) = (place.full.parent(), place.relative.is_empty()) else {
        return Err(Problem::argument("path", "path names no file."));
    };
    let old = match std::fs::metadata(&place.full) {
        Ok(old) if !old.is_file() => return Err(Problem::argument("path", format!("{path} is not a file."))),
        Ok(old) => Some(old),
        Err(_) => None,
    };
    let now = match &old {
        Some(_) => {
            let mut file = File::open(&place.full).map_err(|error| unreadable(path, &error))?;
            Some(hashed(&mut file).map_err(failed)?.0)
        }
        None => None,
    };
    let changed = || {
        Problem::of(
            "file_changed",
            "baseSha256",
            format!("{path} is not the file the app read."),
        )
    };
    if now != base.0 {
        return Err(changed());
    }
    std::fs::create_dir_all(folder).map_err(failed)?;
    let mut beside = tempfile::Builder::new();
    beside.prefix(".nexus-save-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        // As any new file: what the person's own mask leaves of it.
        beside.permissions(std::fs::Permissions::from_mode(0o666));
    }
    let mut file = beside.tempfile_in(folder).map_err(failed)?;
    file.write_all(content).map_err(failed)?;
    match &old {
        Some(old) => {
            file.as_file().set_permissions(old.permissions()).map_err(failed)?;
            file.persist(&place.full).map_err(|error| failed(error.error))?;
        }
        // One that appeared since stays.
        None => {
            file.persist_noclobber(&place.full)
                .map_err(|error| match error.error.kind() {
                    ErrorKind::AlreadyExists => changed(),
                    _ => failed(error.error),
                })?;
        }
    }
    Ok(WriteSessionFileAnswer {
        sha256: hex(Sha256::digest(content)),
        size: Bytes(content.len() as u64),
    })
}
