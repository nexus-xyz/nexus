//! A message's files as an app sends them: the limits, a file, one piece of an upload and how far it is. Storing them
//! on the session's computer is `nexus-workbench`'s `attachments`.

use serde::{Deserialize, Serialize};

// The composer checks the same limits first (FILE_LIMITS, src/workbench/draft-files.ts); change both together.
pub const MAX_FILES: usize = 10;
pub const MAX_FILE_BYTES: usize = 100 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: usize = 200 * 1024 * 1024;
/// The size of a piece the composer sends (CHUNK_BYTES in draft-files.ts). A file this small or smaller travels whole.
pub const CHUNK_BYTES: usize = 4 * 1024 * 1024;

/// A file of a message: its bytes in `data` (base64, a piece-sized file) or already uploaded in pieces (`upload`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileInput {
    pub name: String,
    #[serde(default)]
    pub data: Option<String>,
    #[serde(default)]
    pub upload: Option<String>,
}

/// One piece of an upload, as `wb_attachment_chunk` takes it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chunk {
    pub upload_id: String,
    /// The whole file's size in bytes.
    pub size: u64,
    /// Where this piece starts. 0 starts the upload afresh.
    pub offset: u64,
    /// The piece, base64.
    pub data: String,
    /// The whole file's SHA-256 (hex), checked when the last piece arrives.
    #[serde(default)]
    pub sha256: Option<String>,
    /// The session the file is for: only a message to that session takes it. A new session's is
    /// `nexus_workbench::creation_thread_id` of its creation request. An older app names none: its upload is stored (until the one-day sweep) but `prepare` refuses to attach it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
}

/// How far an upload is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub received: u64,
    pub done: bool,
}
