//! Disposable PDF search indexes and last-page previews. Call from a background worker.
//! Entries contain document text and pixels and can outlive the original until eviction.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use super::pdf_find::PageIndex;
use super::pdf_notes::{id_of, xxh64};
use super::pdf_theme::Theme;

#[cfg(test)]
mod tests;

/// 2: page records carry the page's reading order.
const FORMAT: u32 = 2;
const CACHE_MOST: u64 = 2 * 1024 * 1024 * 1024;
const SAMPLE: usize = 64 * 1024;
const INDEX_MOST: u64 = 128 * 1024 * 1024;
const PREVIEW_MOST: usize = 16 * 1024 * 1024;
const HEADER_MOST: u64 = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CacheKey {
    id: [u8; 32],
}

impl CacheKey {
    /// Use the modification time of the file that supplied the bytes.
    pub fn new(bytes: &[u8], modified: SystemTime) -> Self {
        let tail = &bytes[bytes.len().saturating_sub(SAMPLE)..];
        let mut sample = match id_of(tail) {
            Some(id) => id.into_bytes(),
            None => {
                let mut sample = bytes[..bytes.len().min(SAMPLE)].to_vec();
                sample.extend_from_slice(tail);
                sample
            }
        };
        sample.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        let time = modified.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
        sample.extend_from_slice(&time.as_nanos().to_le_bytes());
        let mut id = [0; 32];
        for (seed, chunk) in id.as_chunks_mut::<8>().0.iter_mut().enumerate() {
            chunk.copy_from_slice(&xxh64(&sample, seed as u64).to_le_bytes());
        }
        Self { id }
    }
}

#[derive(Serialize, Deserialize)]
struct Meta {
    version: u32,
    pages: usize,
}

/// Enough information to lay out the last page before opening the PDF.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Preview {
    pub page: usize,
    pub pages: usize,
    pub points: (f32, f32),
    pub bucket: i32,
    pub theme: Theme,
    pub width: u32,
    pub height: u32,
}

impl Preview {
    fn valid(&self, len: usize) -> bool {
        self.page < self.pages
            && [self.points.0, self.points.1].iter().all(|n| n.is_finite() && *n > 0.)
            && len > 0
            && len <= PREVIEW_MOST
            && self.width.checked_mul(self.height).and_then(|n| n.checked_mul(4)) == Some(len as u32)
    }
}

pub struct Cache {
    root: PathBuf,
    cap: u64,
}

impl Cache {
    pub fn user() -> Option<Self> {
        Some(Self::at(dirs::cache_dir()?.join("Nexus/pdf")))
    }

    pub fn at(root: PathBuf) -> Self {
        Self { root, cap: CACHE_MOST }
    }

    fn directory(&self, key: CacheKey) -> PathBuf {
        use std::fmt::Write;
        let mut name = String::with_capacity(64);
        for byte in key.id {
            write!(name, "{byte:02x}").unwrap();
        }
        self.root.join(name)
    }

    pub fn store_index(&self, key: CacheKey, pages: &[Arc<PageIndex>]) -> Option<()> {
        let mut bytes = Vec::new();
        for page in pages {
            page.to_bytes(&mut bytes)?;
            if bytes.len() as u64 > INDEX_MOST {
                return None;
            }
        }
        let meta = serde_json::to_vec(&Meta {
            version: FORMAT,
            pages: pages.len(),
        })
        .ok()?;
        let dir = self.directory(key);
        fs::create_dir_all(&dir).ok()?;
        write_atomic(&dir, "index.bin", &bytes)?;
        write_atomic(&dir, "meta.json", &meta)?;
        self.evict();
        Some(())
    }

    pub fn load_index(&self, key: CacheKey, pages: usize) -> Option<Vec<Arc<PageIndex>>> {
        let dir = self.directory(key);
        let meta: Meta = read(&dir, "meta.json", HEADER_MOST, |bytes| {
            serde_json::from_slice(bytes).ok()
        })?;
        if meta.version != FORMAT || meta.pages != pages {
            return None;
        }
        let loaded = read(&dir, "index.bin", INDEX_MOST + 8, |bytes| {
            let mut input = checked(bytes)?;
            let mut result = Vec::new();
            for _ in 0..pages {
                result.push(Arc::new(PageIndex::from_bytes(&mut input)?));
            }
            input.is_empty().then_some(result)
        })?;
        touch(&dir);
        Some(loaded)
    }

    pub fn store_preview(&self, key: CacheKey, preview: &Preview, bgra: &[u8]) -> Option<()> {
        if !preview.valid(bgra.len()) {
            return None;
        }
        let mut bytes = serde_json::to_vec(&(FORMAT, preview)).ok()?;
        bytes.push(b'\n');
        bytes.extend_from_slice(bgra);
        let dir = self.directory(key);
        fs::create_dir_all(&dir).ok()?;
        write_atomic(&dir, "preview.raw", &bytes)?;
        self.evict();
        Some(())
    }

    pub fn load_preview(&self, key: CacheKey, page: usize) -> Option<(Preview, Vec<u8>)> {
        let dir = self.directory(key);
        let loaded = read(&dir, "preview.raw", PREVIEW_MOST as u64 + HEADER_MOST, |bytes| {
            let mut parts = checked(bytes)?.splitn(2, |b| *b == b'\n');
            let (version, preview): (u32, Preview) = serde_json::from_slice(parts.next()?).ok()?;
            let pixels = parts.next()?;
            if version != FORMAT || !preview.valid(pixels.len()) {
                return None;
            }
            Some((preview.page == page).then(|| (preview, pixels.to_vec())))
        })??;
        touch(&dir);
        Some(loaded)
    }

    fn evict(&self) {
        let Ok(entries) = fs::read_dir(&self.root) else { return };
        let mut dirs = Vec::new();
        let mut total = 0u64;
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.as_encoded_bytes();
            if name.len() != 64
                || !name.iter().all(u8::is_ascii_hexdigit)
                || !entry.file_type().is_ok_and(|t| t.is_dir())
            {
                continue;
            }
            let Ok(files) = fs::read_dir(entry.path()) else {
                continue;
            };
            let size: u64 = files.flatten().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum();
            let Ok(time) = entry.metadata().and_then(|m| m.modified()) else {
                continue;
            };
            total += size;
            dirs.push((time, entry.path(), size));
        }
        dirs.sort_unstable();
        for (_, path, size) in dirs {
            if total <= self.cap {
                break;
            }
            if fs::remove_dir_all(path).is_ok() {
                total -= size;
            }
        }
    }
}

fn touch(dir: &Path) {
    let _ = set_folder_modified(dir, SystemTime::now());
}

/// Set a folder's modified time, which orders eviction. Windows opens a folder only with backup semantics, and sets
/// its times only with the write-attributes right.
fn set_folder_modified(dir: &Path, time: SystemTime) -> std::io::Result<()> {
    #[cfg(windows)]
    let folder = {
        use std::os::windows::fs::OpenOptionsExt;

        const FILE_WRITE_ATTRIBUTES: u32 = 0x0100;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        fs::OpenOptions::new()
            .access_mode(FILE_WRITE_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(dir)?
    };
    #[cfg(not(windows))]
    let folder = File::open(dir)?;
    folder.set_modified(time)
}

fn write_atomic(dir: &Path, name: &str, bytes: &[u8]) -> Option<()> {
    let mut file = NamedTempFile::new_in(dir).ok()?;
    file.write_all(bytes).ok()?;
    if name != "meta.json" {
        file.write_all(&xxh64(bytes, 0).to_le_bytes()).ok()?;
    }
    file.persist(dir.join(name)).ok()?;
    Some(())
}

fn checked(bytes: &[u8]) -> Option<&[u8]> {
    let (data, hash) = bytes.split_at_checked(bytes.len().checked_sub(8)?)?;
    (xxh64(data, 0).to_le_bytes() == hash).then_some(data)
}

fn read<T>(dir: &Path, name: &str, limit: u64, decode: impl FnOnce(&[u8]) -> Option<T>) -> Option<T> {
    let path = dir.join(name);
    let file = File::open(&path).ok()?;
    let len = file.metadata().ok()?.len();
    if len > limit {
        let _ = fs::remove_file(path);
        return None;
    }
    // Leave room for the EOF probe so a full buffer does not double in size.
    let mut data = Vec::with_capacity(len as usize + 1);
    file.take(limit + 1).read_to_end(&mut data).ok()?;
    if data.len() as u64 <= limit
        && let Some(value) = decode(&data)
    {
        Some(value)
    } else {
        let _ = fs::remove_file(path);
        None
    }
}
