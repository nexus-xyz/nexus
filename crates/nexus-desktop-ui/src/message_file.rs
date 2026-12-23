//! The data files a chat's message takes, in Desktop and in the browser: which ones, how many, and why one is left out.
//! The images of a message are in [`crate::message_image`].

use crate::message_image::Prepared;

const MB: usize = 1024 * 1024;

/// A file from a browser paste, drop or file picker. The field takes the bytes after the event ends.
pub struct Offered {
    pub name: String,
    pub media_type: String,
    pub size: usize,
    pub bytes: std::pin::Pin<Box<dyn Future<Output = Result<Vec<u8>, String>>>>,
}

/// What Gateway takes in one question (`CHAT_FILE_LIMITS`): files, and bytes each. Images and files share
/// [`crate::message_image::IMAGE_TOTAL_BYTES`].
pub const FILE_COUNT: usize = 8;
pub const FILE_BYTES: usize = 5 * MB;
/// The longest name Gateway takes, in characters.
const NAME: usize = 200;

/// What a drop on a chat takes, under its label.
pub const DROP_LABEL: &str = "Drop images or files to attach them";
pub const DROP_HINT: &str = "Images, CSV, JSON, text and Excel files";

const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// The data files Gateway reads in a chat, by extension (`CHAT_FILE_LIMITS.types` in `api.ts`).
pub const DATA_FILE_TYPES: [(&str, &str); 7] = [
    ("csv", "text/csv"),
    ("tsv", "text/tab-separated-values"),
    ("json", "application/json"),
    ("txt", "text/plain"),
    ("md", "text/markdown"),
    ("markdown", "text/markdown"),
    ("xlsx", XLSX),
];

/// A name's extension, in lower case.
pub fn extension(name: &str) -> Option<String> {
    name.rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
}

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

/// A data file's type from its name's extension. `None`: a chat does not take the file.
pub fn data_file_type(name: &str) -> Option<&'static str> {
    let extension = extension(name)?;
    DATA_FILE_TYPES
        .iter()
        .find(|(known, _)| *known == extension)
        .map(|(_, media_type)| *media_type)
}

/// `name` as Gateway takes it: no slashes or control characters, and not too long. The extension stays.
pub fn sent_name(name: &str) -> String {
    let safe = |c: char| {
        if c == '/' || c == '\\' || c.is_control() {
            '_'
        } else {
            c
        }
    };
    let name: String = name.chars().map(safe).collect();
    let over = name.chars().count().saturating_sub(NAME);
    let (stem, extension) = name.rsplit_once('.').unwrap_or((&name, ""));
    let kept = stem.chars().count().saturating_sub(over);
    if over == 0 || kept == 0 {
        return name.chars().take(NAME).collect();
    }
    let stem: String = stem.chars().take(kept).collect();
    if extension.is_empty() {
        stem
    } else {
        format!("{stem}.{extension}")
    }
}

/// Why a file of `size` bytes is too large. It can be asked before the file is read.
pub fn too_large(name: &str, size: usize) -> Option<String> {
    (size > FILE_BYTES).then(|| format!("{name} is too large: a file may be at most {} MB.", FILE_BYTES / MB))
}

/// One data file to send, or why Gateway would refuse it.
pub fn prepare(name: &str, bytes: Vec<u8>) -> Result<Prepared, String> {
    let Some(media_type) = data_file_type(name) else {
        return Err(format!("{name} is not a CSV, JSON, text or Excel file."));
    };
    if bytes.is_empty() {
        return Err(format!("{name} is empty."));
    }
    if let Some(why) = too_large(name, bytes.len()) {
        return Err(why);
    }
    if media_type == XLSX {
        // An Excel file is a ZIP.
        if !bytes.starts_with(b"PK\x03\x04") {
            return Err(format!("{name} is not an Excel file Nexus can read."));
        }
    } else if bytes.contains(&0) || std::str::from_utf8(&bytes).is_err() {
        return Err(format!(
            "{name} is not UTF-8 text. Save it as UTF-8, then attach it again."
        ));
    }
    Ok(Prepared {
        name: name.to_owned(),
        media_type,
        bytes,
        thumbnail: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chat_takes_data_files_it_can_read() {
        let why = |name: &str, bytes: &[u8]| prepare(name, bytes.to_vec()).err();
        let taken = prepare("Sales.CSV", b"a,b\n1,2".to_vec()).map(|file| file.media_type);
        assert_eq!(taken, Ok("text/csv"));
        assert_eq!(why("book.xlsx", b"PK\x03\x04rest"), None);
        assert_eq!(
            why("book.xlsx", b"a,b").as_deref(),
            Some("book.xlsx is not an Excel file Nexus can read.")
        );
        assert_eq!(why("empty.txt", b"").as_deref(), Some("empty.txt is empty."));
        assert!(why("old.csv", b"caf\xe9").is_some_and(|why| why.contains("UTF-8")));
        assert!(why("app.exe", b"MZ").is_some());
        assert!(why("big.txt", &vec![b'a'; FILE_BYTES + 1]).is_some_and(|why| why.ends_with("at most 5 MB.")));
    }

    #[test]
    fn a_name_fits_and_keeps_its_extension() {
        assert_eq!(sent_name("a/b\\c\n.csv"), "a_b_c_.csv");
        let long = sent_name(&format!("{}.csv", "é".repeat(300)));
        assert_eq!((long.chars().count(), long.ends_with("é.csv")), (NAME, true));
        assert_eq!(sent_name(&"x".repeat(300)).len(), NAME);
    }
}
