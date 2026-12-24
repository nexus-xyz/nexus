//! What a Code session's transcript shows, at its old path: the blocks live in `nexus-desktop-transcript`, which builds
//! for the browser too. Only what needs this computer stays here.

pub use nexus_desktop_transcript::code_blocks::*;

/// A tool's image as the full-size viewer takes it (`image_viewer.rs`).
pub trait ToolImageExt {
    fn attachment(&self) -> nexus_desktop_services::attachments::Attachment;
}

impl ToolImageExt for ToolImage {
    fn attachment(&self) -> nexus_desktop_services::attachments::Attachment {
        nexus_desktop_services::attachments::image_attachment(
            self.name.clone(),
            self.media_type,
            std::sync::Arc::new(self.image.bytes.clone()),
        )
    }
}
