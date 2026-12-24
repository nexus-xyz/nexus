//! A message the person sent, as a transcript shows it in a session (`code_view.rs`) and a side chat: its images,
//! the files and artifacts it carried as cards and chips, then its text as a bubble at the column's right.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_models::attached_files;
use nexus_desktop_services::{artifact_refs, attachments};
use nexus_desktop_ui::palette::Palette;

pub use nexus_desktop_transcript::user_message::user_bubble;

/// What a sent message shows as its text: without the files list and the artifacts block the agent read
/// (`attached_files.rs`, `artifact_refs.rs`), which show as cards and chips. Copy copies this.
pub fn shown_text(text: &str) -> String {
    artifact_refs::split(&attached_files::split(text).0).0
}

/// The opening prompt and the stored message share the same image and bubble layout. The files it carried
/// (`attached_files.rs`) show as cards and the artifacts it referenced (`artifact_refs.rs`) as chips over the bubble,
/// not as the lists the agent read; `on_artifact` opens an artifact, and `on_file` a file in the Workbench.
pub fn user_prompt(
    text: String,
    marks: Vec<(std::ops::Range<usize>, HighlightStyle)>,
    images: Option<AnyElement>,
    palette: Palette,
    on_artifact: Option<crate::artifact_chip_menu::ArtifactActions>,
    on_file: Option<crate::sent_files::OpenFile>,
) -> Div {
    // The files list is the text's end, after the artifacts block: it comes off first.
    let files_at = attached_files::block_start(&text);
    let (rest, files) = attached_files::split(&text);
    let (body, refs) = artifact_refs::split(&rest);
    let files = attached_files::without_artifact_sources(files, &refs);
    let cards = (!files.is_empty()).then(|| crate::sent_files::sent_files("code-sent", &files, palette, on_file));
    let chips = (!refs.is_empty()).then(|| {
        let mut draft = attachments::Draft::default();
        let _ = draft.add_artifacts(
            refs.into_iter()
                .map(|reference| attachments::Attachment::artifact(reference, None))
                .collect(),
        );
        h_flex()
            .w_full()
            .justify_end()
            .child(crate::attachment_chips::artifact_chips(
                "code-sent",
                &draft,
                palette,
                None,
                None,
                None,
                on_artifact,
            ))
    });
    // Find's marks hold only before the lists: they show as cards and chips, and text after them moved up.
    let end = artifact_refs::block_start(&rest).or(files_at).unwrap_or(text.len());
    let marks: Vec<_> = marks.into_iter().filter(|(range, _)| range.end <= end).collect();
    let text = body;
    // A message of images or files only has no bubble.
    let bubble = (!text.is_empty()).then(|| user_bubble(text, marks, palette));
    v_flex()
        .w_full()
        .items_end()
        .gap(px(8.))
        .children(images)
        .children(cards)
        .children(chips)
        .children(bubble)
}
