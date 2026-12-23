//! A message the person sent, as a transcript shows it: the files it carried as cards, then its text as a bubble at the
//! column's right.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::message_text::MessageText;
use nexus_desktop_ui::palette::Palette;

use crate::file_card::{FileCard, file_card};
use crate::{attached_files, mention_pills, stacked_replies};

/// A sent message from its raw text: a card for each file it names (`attached_files.rs`) over its bubble. The files
/// are on the session's computer, so a card has no click here; Desktop draws cards that open (`sent_files.rs`).
pub fn sent_message(text: &str, palette: Palette) -> Div {
    let (body, files) = attached_files::split(text);
    let cards = (!files.is_empty()).then(|| {
        h_flex()
            .w_full()
            .flex_wrap()
            .justify_end()
            .gap(px(6.))
            .children(files.into_iter().enumerate().map(|(index, file)| {
                let kind = file.kind();
                let card = FileCard {
                    id: ElementId::NamedInteger("sent-file".into(), index as u64),
                    name: file.name.into(),
                    label: kind.label.into(),
                    detail: tr(kind.word),
                    thumbnail: None,
                    progress: None,
                };
                file_card(card, None, palette)
            }))
    });
    let bubble = (!body.is_empty()).then(|| user_bubble(body, Vec::new(), palette));
    v_flex()
        .w_full()
        .items_end()
        .gap(px(8.))
        .children(cards)
        .children(bubble)
}

/// A person's message as a bubble at the column's right (`.msg-user`: the bubble tone, 14/22).
/// `marks`: find's matches in the text (`code_find.rs`).
pub fn user_bubble(
    text: impl Into<SharedString>,
    marks: Vec<(std::ops::Range<usize>, HighlightStyle)>,
    palette: Palette,
) -> impl IntoElement {
    let text = text.into();
    let empty = text.is_empty();
    // A message that quotes passages (stacked replies, `stacked_replies.rs`) draws each quote muted behind a bar. A
    // search's marks index the whole text, so a marked message stays one run.
    let segments = stacked_replies::segments(&text);
    let quoted = marks.is_empty() && segments.iter().any(|(quote, _)| *quote);
    let body = if quoted {
        v_flex()
            .min_w(px(0.))
            .gap(px(4.))
            .children(segments.into_iter().enumerate().map(|(ix, (quote, part))| {
                let part = MessageText::new(("user-text", ix), part);
                if quote {
                    h_flex()
                        .items_stretch()
                        .gap(px(10.))
                        .text_color(palette.muted)
                        .child(
                            div()
                                .flex_none()
                                .w(px(2.))
                                .my(px(2.))
                                .rounded(px(1.))
                                .bg(palette.border),
                        )
                        .child(div().min_w(px(0.)).child(part))
                        .into_any_element()
                } else {
                    div().min_w(px(0.)).child(part).into_any_element()
                }
            }))
            .into_any_element()
    } else if marks.is_empty() {
        // A sent message's mentions read as the composer drew them: pills of a glyph and a label.
        let (shown, pills) = mention_pills::display(&text);
        let glyphs = pills
            .iter()
            .map(|pill| (pill.glyph.clone(), mention_pills::shown_glyph(&pill.mentioned, palette)))
            .collect();
        let ranges = pills.into_iter().map(|pill| pill.range).collect();
        div()
            .min_w(px(0.))
            .child(
                MessageText::new("user-text", shown)
                    .with_pills(ranges, palette.selected)
                    .with_pill_glyphs(glyphs),
            )
            .into_any_element()
    } else {
        div()
            .min_w(px(0.))
            .child(MessageText::new("user-text", text).with_highlights(marks))
            .into_any_element()
    };
    h_flex().w_full().justify_end().when(!empty, |row| {
        row.child(
            h_flex()
                .debug_selector(|| "user-bubble".into())
                .max_w(relative(0.8))
                .items_end()
                .gap(px(10.))
                .px(px(14.))
                .py(px(8.))
                .rounded(px(12.))
                .bg(palette.bubble)
                .text_size(px(14.))
                .line_height(px(22.))
                .child(body),
        )
    })
}
