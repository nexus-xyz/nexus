//! The type of an attached file, from its name.

/// The data files Gateway reads in a chat, by extension (`CHAT_FILE_LIMITS.types` in `api.ts`).
pub const DATA_FILE_TYPES: [(&str, &str); 7] = [
    ("csv", "text/csv"),
    ("tsv", "text/tab-separated-values"),
    ("json", "application/json"),
    ("txt", "text/plain"),
    ("md", "text/markdown"),
    ("markdown", "text/markdown"),
    (
        "xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ),
];

/// An image's type from its name's extension.
pub fn image_type(name: &str) -> Option<&'static str> {
    match extension(name)?.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

/// A data file's type from its name's extension, as Gateway reads it (`dataFileType` in `data-files.tsx`).
pub fn data_file_type(name: &str) -> Option<&'static str> {
    let extension = extension(name)?;
    DATA_FILE_TYPES
        .iter()
        .find(|(known, _)| *known == extension)
        .map(|(_, media_type)| *media_type)
}

fn extension(name: &str) -> Option<String> {
    name.rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
}
