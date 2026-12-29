//! Channel files are private. Take bytes from the authenticated file endpoint only.
//! A filename can suggest a decoder for a generic upload. It cannot supply a URL.
use nexus_board_client::{Attachment, MAX_ATTACHMENT_BYTES};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VideoFormat {
    Mp4,
    QuickTime,
    Webm,
}

impl VideoFormat {
    pub fn mime(self) -> &'static str {
        match self {
            Self::Mp4 => "video/mp4",
            Self::QuickTime => "video/quicktime",
            Self::Webm => "video/webm",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => ".mp4",
            Self::QuickTime => ".mov",
            Self::Webm => ".webm",
        }
    }

    pub(super) fn accepts(self, bytes: &[u8]) -> bool {
        match self {
            Self::Webm => bytes.starts_with(b"\x1a\x45\xdf\xa3") && bytes.len() > 8,
            Self::Mp4 | Self::QuickTime => {
                bytes.len() >= 12
                    && (bytes.get(4..8) == Some(b"ftyp")
                        || self == Self::QuickTime && matches!(&bytes[4..8], b"moov" | b"mdat" | b"wide"))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Image(&'static str),
    Video(VideoFormat),
}

pub(crate) fn video_type(name: &str) -> Option<VideoFormat> {
    match crate::ui::message_file::extension(name)?.as_str() {
        "mp4" | "m4v" => Some(VideoFormat::Mp4),
        "mov" => Some(VideoFormat::QuickTime),
        "webm" => Some(VideoFormat::Webm),
        _ => None,
    }
}

pub(crate) fn kind(file: &Attachment) -> Option<Kind> {
    if file.size == 0 || file.size > MAX_ATTACHMENT_BYTES {
        return None;
    }
    let mime = file.content_type.split(';').next()?.trim().to_ascii_lowercase();
    match mime.as_str() {
        "image/png" | "image/x-png" => Some(Kind::Image("image/png")),
        "image/jpg" | "image/jpeg" => Some(Kind::Image("image/jpeg")),
        "image/gif" => Some(Kind::Image("image/gif")),
        "image/webp" => Some(Kind::Image("image/webp")),
        "video/webm" => Some(Kind::Video(VideoFormat::Webm)),
        "video/quicktime" => Some(Kind::Video(VideoFormat::QuickTime)),
        "video/mp4" | "video/x-m4v" => Some(Kind::Video(VideoFormat::Mp4)),
        "" | "application/octet-stream" | "binary/octet-stream" => crate::ui::message_file::image_type(&file.name)
            .map(Kind::Image)
            .or_else(|| video_type(&file.name).map(Kind::Video)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Attachment, Kind, MAX_ATTACHMENT_BYTES, VideoFormat, kind};

    fn file(name: &str, content_type: &str) -> Attachment {
        Attachment {
            id: "1".into(),
            name: name.into(),
            content_type: content_type.into(),
            size: 256,
        }
    }

    #[test]
    fn generic_uploads_get_a_viewer_but_active_content_never_does() {
        let generic = "application/octet-stream";
        assert_eq!(kind(&file("shot.PNG", generic)), Some(Kind::Image("image/png")));
        assert_eq!(
            kind(&file("screen", "Image/JPEG; charset=utf-8")),
            Some(Kind::Image("image/jpeg"))
        );
        assert_eq!(
            kind(&file("screen.MOV", generic)),
            Some(Kind::Video(VideoFormat::QuickTime))
        );
        assert_eq!(kind(&file("film.m4v", generic)), Some(Kind::Video(VideoFormat::Mp4)));
        assert_eq!(
            kind(&file("film", "video/webm; codecs=vp9")),
            Some(Kind::Video(VideoFormat::Webm))
        );
        assert_eq!(kind(&file("report.pdf", generic)), None);
        assert_eq!(kind(&file("spoof.mp4", "text/html")), None);
        assert_eq!(kind(&file("plot.svg", "image/svg+xml")), None);
        let mut big = file("large.png", "image/png");
        big.size = MAX_ATTACHMENT_BYTES + 1;
        assert_eq!(kind(&big), None);
        big.size = 0;
        assert_eq!(kind(&big), None);
    }

    #[test]
    fn reject_mismatched_or_truncated_video_bytes() {
        let mp4 = b"\0\0\0\x14ftypisom\0\0\0\0isom";
        let webm = b"\x1a\x45\xdf\xa3\x9fwebm";
        assert!(VideoFormat::Mp4.accepts(mp4));
        assert!(VideoFormat::Webm.accepts(webm));
        assert!(!VideoFormat::Webm.accepts(mp4));
        assert!(!VideoFormat::Mp4.accepts(webm));
        assert!(!VideoFormat::Mp4.accepts(b"<html>"));
        assert!(!VideoFormat::QuickTime.accepts(b"<script>broken()</script>"));
    }
}
