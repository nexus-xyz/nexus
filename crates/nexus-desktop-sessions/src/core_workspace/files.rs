//! The files of a session's folder: the list, the search, and one file to show, to play or to save.

use std::path::Path;
use std::time::Instant;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nexus_protocol::ops::{
    GetSessionGit, ListSessionFiles, ReadSessionFile, ReadSessionOutput, SearchSessionFiles, WriteSessionFile,
};
use nexus_protocol::wire::Bytes;
use nexus_protocol::workspace::{
    BaseHash, Encoding, EntryKind, FileMatch, GetSessionGitArgs, ListSessionFilesArgs, ReadSessionFileAnswer,
    ReadSessionFileArgs, ReadSessionOutputArgs, SearchBy, SearchSessionFilesArgs, WriteSessionFileArgs,
};
use nexus_protocol_client::Client;
use nexus_workbench::output_files::{self, Preview, Status};
use nexus_workbench::output_media::{self, MediaChunk};
use nexus_workbench::project_files::{self, SearchMatch, SearchResult};
use serde_json::{Value, json};

use super::{CoreWorkspace, Got, Miss, json, said, text};

const CHANGED: &str = "The file changed while it loaded. Load it again.";

/// A file that the person named.
pub(super) struct Named {
    path: String,
    /// It is not in the session's folder.
    outside: bool,
}

impl Named {
    /// A file of the session's folder, by its path there.
    pub(super) fn inside(path: &str) -> Named {
        Named {
            path: path.to_owned(),
            outside: false,
        }
    }
}

/// A part of a file, from the byte asked for.
struct Part {
    bytes: Vec<u8>,
    size: u64,
    sha256: String,
    media_type: Option<String>,
}

/// Whether `path` says where it is by itself, on any computer.
fn absolute(path: &str) -> bool {
    let drive = path.as_bytes().get(1) == Some(&b':') && path.starts_with(|c: char| c.is_ascii_alphabetic());
    path.starts_with(['/', '\\', '~']) || drive
}

/// `path` from `folder`, when it is inside it.
fn below(folder: &str, path: &str) -> Option<String> {
    let rest = path.strip_prefix(folder.trim_end_matches(['/', '\\']))?;
    rest.strip_prefix(['/', '\\']).map(str::to_owned)
}

/// `relative` in `folder`, as the folder's computer writes it.
fn joined(folder: &str, relative: &str) -> String {
    let start = folder.trim_end_matches(['/', '\\']);
    match folder.contains('\\') && !folder.contains('/') {
        true => format!("{start}\\{}", relative.replace('/', "\\")),
        false => format!("{start}/{relative}"),
    }
}

/// A match as the search view draws it: columns in characters, from 1.
fn found(hit: FileMatch) -> Option<SearchMatch> {
    let (text, mark, column) = (hit.text?, hit.mark?, hit.column?);
    let mut units = 0;
    let before = text.chars().take_while(|c| {
        units += u32::try_from(c.len_utf16()).unwrap_or(1);
        units <= mark.start
    });
    let before = u32::try_from(before.count()).unwrap_or(u32::MAX);
    let start = column.saturating_sub(mark.start).max(1);
    Some(SearchMatch {
        path: hit.path,
        line: hit.line?,
        column: start.saturating_add(before),
        start,
        text,
    })
}

impl CoreWorkspace {
    /// Every file that git does not ignore, up to the workbench's own cap.
    pub(super) async fn files(&self) -> Got<Value> {
        let mut args = ListSessionFilesArgs {
            session: self.session.clone(),
            path: String::new(),
            cursor: None,
            limit: None,
            recursive: true,
        };
        let mut files: Vec<String> = Vec::new();
        loop {
            let page = self.read::<ListSessionFiles>(&args).await?;
            let shown = page
                .entries
                .into_iter()
                .filter(|entry| !entry.ignored && entry.kind != EntryKind::Folder);
            files.extend(shown.map(|entry| entry.path));
            args.cursor = page.next;
            if args.cursor.is_none() || files.len() > nexus_workbench::files::MAX_FILES {
                break;
            }
        }
        let truncated = files.len() > nexus_workbench::files::MAX_FILES;
        files.truncate(nexus_workbench::files::MAX_FILES);
        Ok(json!({ "files": files, "truncated": truncated }))
    }

    pub(super) async fn search(&self, args: &Value) -> Got<Value> {
        let query = text(args, "query")?;
        project_files::check_query(query).map_err(Miss::Said)?;
        let mut result = SearchResult {
            matches: Vec::new(),
            truncated: false,
        };
        let mut search = SearchSessionFilesArgs {
            session: self.session.clone(),
            query: query.to_owned(),
            by: SearchBy::Text,
            path: String::new(),
            cursor: None,
            limit: None,
            case_sensitive: args["caseSensitive"].as_bool().unwrap_or(false),
        };
        let until = Instant::now() + project_files::SEARCH_FOR;
        loop {
            let page = self.read::<SearchSessionFiles>(&search).await?;
            let shown = page.matches.into_iter().filter(|hit| !hit.ignored);
            result.matches.extend(shown.filter_map(found));
            search.cursor = page.next;
            result.truncated = search.cursor.is_some() || result.matches.len() >= project_files::MAX_MATCHES;
            if search.cursor.is_none() || result.matches.len() >= project_files::MAX_MATCHES || Instant::now() > until {
                break;
            }
        }
        result.matches.truncate(project_files::MAX_MATCHES);
        json(result)
    }

    /// The session's folder on its computer. It can move, so the server says it each time unless the caller did.
    pub(super) async fn folder(&self) -> Got<String> {
        if let Some(folder) = &self.folder {
            return Ok(folder.clone());
        }
        let args = GetSessionGitArgs {
            session: self.session.clone(),
            repo: None,
        };
        let git = self.read::<GetSessionGit>(&args).await?;
        git.folder.ok_or(Miss::Elsewhere)
    }

    async fn named(&self, path: &str) -> Got<Named> {
        let inside = match absolute(path) {
            true => below(&self.folder().await?, path),
            false => Some(path.to_owned()),
        };
        Ok(Named {
            outside: inside.is_none(),
            path: inside.unwrap_or_else(|| path.to_owned()),
        })
    }

    async fn page(&self, file: &Named, offset: u64, length: Option<u64>) -> Got<ReadSessionFileAnswer> {
        let (session, path) = (self.session.clone(), file.path.clone());
        let offset = Some(Bytes(offset));
        let length = length.map(|length| u32::try_from(length).unwrap_or(u32::MAX));
        let read = match file.outside {
            true => {
                let args = ReadSessionOutputArgs {
                    session,
                    path,
                    offset,
                    length,
                };
                self.read::<ReadSessionOutput>(&args).await
            }
            false => {
                let args = ReadSessionFileArgs {
                    session,
                    path,
                    offset,
                    length,
                };
                self.read::<ReadSessionFile>(&args).await
            }
        };
        read.map_err(|miss| match &miss {
            // Not when the folder itself is gone: that names no argument.
            Miss::Refused(error) if error.code == "file_not_found" && error.param.is_some() => {
                Miss::Said(output_files::MISSING.into())
            }
            _ => miss,
        })
    }

    /// `file` from byte `offset`, at most what `most` says for its size and what it is. A file that turns out to be
    /// outside the folder, through a link, is read as one from then on.
    async fn part(&self, file: &mut Named, offset: u64, most: impl Fn(&ReadSessionFileAnswer) -> u64) -> Got<Part> {
        let mut page = self.page(file, offset, None).await;
        if page
            .as_ref()
            .is_err_and(|miss| miss.code() == Some("path_outside_session"))
        {
            file.outside = true;
            page = self.page(file, offset, None).await;
        }
        let mut page = page?;
        let (size, sha256, media_type) = (page.size.0, page.sha256.clone(), page.media_type.clone());
        if offset > size {
            return said(CHANGED);
        }
        let most = most(&page);
        let mut bytes = Vec::new();
        loop {
            if page.sha256 != sha256 {
                return said(CHANGED);
            }
            match page.encoding {
                Encoding::Utf8 => bytes.extend_from_slice(page.content.as_bytes()),
                _ => bytes.extend(STANDARD.decode(&page.content).map_err(|_| Miss::Elsewhere)?),
            }
            let read = bytes.len() as u64;
            let (Some(next), true) = (page.next_offset, read < most) else {
                break;
            };
            page = self.page(file, next.0, Some(most - read)).await?;
        }
        bytes.truncate(usize::try_from(most).unwrap_or(usize::MAX));
        Ok(Part {
            bytes,
            size,
            sha256,
            media_type,
        })
    }

    /// The start of a short text file.
    pub(super) async fn first_page(&self, file: Named) -> Option<String> {
        let page = self.page(&file, 0, None).await.ok()?;
        (page.encoding == Encoding::Utf8).then_some(page.content)
    }

    /// The path that the view shows: the whole one.
    async fn shown(&self, file: &Named) -> Got<String> {
        match file.outside {
            true => Ok(file.path.clone()),
            false => Ok(joined(&self.folder().await?, &file.path)),
        }
    }

    /// `wb_file_preview`, as `nexus_workbench::output_files` answers it.
    pub(super) async fn preview(&self, args: &Value) -> Got<Value> {
        let (path, copy) = (text(args, "path")?, args["copy"].as_bool().unwrap_or(false));
        let name = Path::new(path);
        if copy && !output_files::can_open(name) {
            return said(output_files::NOT_OPENED);
        }
        let office = copy && output_files::is_office(name);
        let piece = args["offset"].as_u64();
        let limit = |media: Option<&str>| match media {
            Some("application/pdf") => Some(output_files::MAX_PDF),
            Some(media) if media.starts_with("image/") => Some(output_files::MAX_MEDIA),
            _ => office.then_some(output_files::MAX_MEDIA),
        };
        let mut file = self.named(path).await?;
        let read = self.part(&mut file, piece.unwrap_or(0), |first| {
            match limit(first.media_type.as_deref()) {
                Some(limit) if first.size.0 > limit => 0,
                Some(_) if piece.is_some() => output_media::CHUNK,
                Some(limit) => limit,
                // One more says that there is more.
                None => output_files::MAX_TEXT + 1,
            }
        });
        let read = read.await?;
        let limit = limit(read.media_type.as_deref());
        // The view shows a video or an Office file as it shows any file it cannot read.
        let shown =
            |media: &str| media.starts_with("image/") || media.starts_with("text/") || media == "application/pdf";
        let media_type = match office {
            true => "application/octet-stream".to_owned(),
            false => read
                .media_type
                .filter(|media| shown(media))
                .unwrap_or("text/plain".into()),
        };
        // The later pieces of a file only bring bytes.
        let path = match piece {
            Some(1..) => file.path.clone(),
            _ => self.shown(&file).await?,
        };
        let mut preview = Preview {
            path,
            media_type,
            size: read.size,
            outside_project: file.outside,
            text: None,
            data: None,
            truncated: false,
            status: Status::Ready,
            offset: None,
        };
        match limit {
            Some(limit) if read.size > limit => preview.status = Status::TooLarge,
            Some(_) => {
                preview.data = Some(STANDARD.encode(read.bytes));
                preview.offset = piece;
            }
            None => {
                preview.truncated = read.size > output_files::MAX_TEXT;
                preview.text = readable(read.bytes, preview.truncated);
                if preview.text.is_none() {
                    preview.status = Status::Unsupported;
                }
            }
        }
        json(preview)
    }

    /// `wb_file_read`: a file's text.
    pub(super) async fn read_text(&self, args: &Value) -> Got<Value> {
        let mut file = self.named(text(args, "path")?).await?;
        let read = self.part(&mut file, 0, |_| project_files::MAX_READ + 1).await?;
        if file.outside {
            return Err(Miss::Elsewhere);
        }
        let truncated = read.size > project_files::MAX_READ;
        let text = readable(read.bytes, truncated);
        json(project_files::FileText {
            path: file.path,
            binary: text.is_none(),
            text,
            truncated,
            size: read.size,
        })
    }

    /// `wb_file_media`: a piece of a picture or a video that a reply shows by itself.
    pub(super) async fn media(&self, args: &Value) -> Got<Value> {
        let path = text(args, "path")?;
        let offset = args["offset"].as_u64().unwrap_or(0);
        let Some(media_type) = output_media::media_type(Path::new(path)) else {
            return said(output_media::NOT_MEDIA);
        };
        let limit = output_media::limit(media_type);
        let mut file = self.named(path).await?;
        if file.outside {
            return said(output_media::OUTSIDE_PROJECT);
        }
        let most = |first: &ReadSessionFileAnswer| if first.size.0 > limit { 0 } else { output_media::CHUNK };
        let read = self.part(&mut file, offset, most).await?;
        if file.outside {
            return said(output_media::OUTSIDE_PROJECT);
        }
        // A link can have another name than its file.
        if read.media_type.as_deref() != Some(media_type) {
            return said(output_media::NOT_MEDIA);
        }
        let fits = read.size <= limit;
        json(MediaChunk {
            path: file.path,
            media_type: media_type.into(),
            size: read.size,
            offset,
            data: fits.then(|| STANDARD.encode(read.bytes)),
            status: if fits { "ready" } else { "tooLarge" }.into(),
        })
    }

    /// `wb_file_write`: saves the text while the file still holds what the person opened.
    pub(super) async fn write(&self, args: &Value) -> Got<Value> {
        let (expected, new) = (text(args, "expected")?, text(args, "text")?);
        if new.len() as u64 > output_files::MAX_TEXT || expected.len() as u64 > output_files::MAX_TEXT {
            return said(output_files::WRITE_TOO_LARGE);
        }
        let most = self.client.hello().and_then(|hello| hello.limits.file_bytes);
        let large = most.is_some_and(|most| new.len() > most as usize);
        if large {
            self.extras()?;
        }
        let mut file = self.named(text(args, "path")?).await?;
        let now = self.part(&mut file, 0, |_| output_files::MAX_TEXT + 1).await?;
        if file.outside {
            return said(output_files::NOT_IN_PROJECT);
        }
        if now.bytes != expected.as_bytes() {
            return said(output_files::CHANGED_ON_DISK);
        }
        let saved = if large {
            self.write_large(file.path, new, now.sha256).await
        } else {
            let write = WriteSessionFileArgs {
                session: self.session.clone(),
                path: file.path,
                content: new.to_owned(),
                encoding: Encoding::Utf8,
                base_sha256: BaseHash(Some(now.sha256)),
                idempotency_key: Client::new_key(),
            };
            self.change::<WriteSessionFile>(&write).await.map(drop)
        };
        match saved {
            Ok(()) => Ok(Value::Null),
            Err(miss) if miss.code() == Some("file_changed") => said(output_files::CHANGED_ON_DISK),
            Err(miss) => Err(miss),
        }
    }
}

/// `bytes` as text, or None for a binary file. `cut`: the last character can be half there.
fn readable(mut bytes: Vec<u8>, cut: bool) -> Option<String> {
    if cut {
        bytes.truncate(usize::try_from(output_files::MAX_TEXT).unwrap_or(usize::MAX));
    }
    if bytes.contains(&0) {
        return None;
    }
    match std::str::from_utf8(&bytes) {
        Err(error) if !cut || error.error_len().is_some() => return None,
        Err(error) => bytes.truncate(error.valid_up_to()),
        Ok(_) => {}
    }
    String::from_utf8(bytes).ok()
}
