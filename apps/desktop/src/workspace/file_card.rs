//! A file's card, the same in the composer, in a message being edited and in a sent message (Nexus page "Desktop: file
//! attachment flow"): a tile with the file's kind ("PDF") or an image's thumbnail, the name, and a line under it (its
//! kind, with its size in the composer, or how much has gone up). The composer adds its ✕; a sent message's card opens
//! the file, and its menu reveals it or copies its path.
//!
//! A sent message's files are read back from its text (`attached_files.rs`): the agent still gets their paths, and the
//! person sees cards.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::component::menu::{ContextMenuExt, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, ClipboardItem, Div, ElementId, ObjectFit, SharedString, Stateful, div, img, px, relative};

use super::attached_files::SentFile;
use crate::i18n::tr;
use crate::palette::Palette;
use crate::ui::format;

/// A card's width: a long name truncates, so cards line up in rows.
pub(super) const WIDTH: f32 = 232.;
/// The tile's side: the kind's label or an image's thumbnail.
const TILE: f32 = 32.;

/// What one card shows.
pub(super) struct FileCard {
    pub id: ElementId,
    pub name: SharedString,
    /// The kind's short label, on the tile when there is no thumbnail ("PDF").
    pub label: SharedString,
    /// The line under the name.
    pub detail: SharedString,
    pub thumbnail: Option<Arc<gpui_kit::Image>>,
    /// How much has gone up, 0 to 1, while the file goes up in pieces: a 2 px bar along the card's foot.
    pub progress: Option<f32>,
}

/// One card. `trailing` goes at its end (the composer's ✕).
pub(super) fn file_card(card: FileCard, trailing: Option<AnyElement>, palette: Palette) -> Stateful<Div> {
    let tile = match card.thumbnail {
        Some(thumbnail) => img(thumbnail)
            .flex_none()
            .size(px(TILE))
            .rounded(px(6.))
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => div()
            .flex_none()
            .size(px(TILE))
            .rounded(px(6.))
            .bg(palette.hover)
            .flex()
            .items_center()
            .justify_center()
            .font_family(crate::pages::ui::MONO)
            .text_size(px(10.))
            .text_color(palette.muted)
            .child(card.label)
            .into_any_element(),
    };
    h_flex()
        .id(card.id)
        .debug_selector(|| "file-card".into())
        .relative()
        .flex_none()
        .w(px(WIDTH))
        .p(px(6.))
        .pr(px(if trailing.is_some() { 4. } else { 10. }))
        .gap(px(10.))
        .rounded(px(crate::tokens::radius::CARD))
        .bg(palette.selected)
        .border_1()
        .border_color(palette.border)
        .overflow_hidden()
        .child(tile)
        .child(
            v_flex()
                .flex_1()
                .min_w(px(0.))
                .child(
                    div()
                        .truncate()
                        .text_size(px(13.))
                        .line_height(px(18.))
                        .text_color(palette.foreground)
                        .child(card.name),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(palette.faint)
                        .child(card.detail),
                ),
        )
        .children(trailing)
        .when_some(card.progress, |row, share| {
            row.child(
                div()
                    .absolute()
                    .left(px(8.))
                    .right(px(8.))
                    .bottom_0()
                    .h(px(2.))
                    .rounded(px(1.))
                    .bg(palette.hover)
                    .overflow_hidden()
                    .child(div().h_full().w(relative(share)).bg(palette.muted)),
            )
        })
}

/// "PDF · 1.2 MB": the kind's word and the size.
pub(super) fn detail(word: &str, bytes: usize) -> String {
    format!("{word} · {}", format::attachment_size(bytes))
}

/// Open a sent file in this computer's app for it, or show it in its folder. A file that is not here (a server's
/// session, or deleted since) does nothing: the card cannot know without touching the disk while it draws.
fn open_here(path: &Path, reveal: bool, cx: &mut gpui_kit::App) {
    if !path.is_file() {
        log::info!("an attached file is not on this computer: {}", path.display());
        return;
    }
    if reveal {
        cx.reveal_path(path);
    } else {
        cx.open_with_system(path);
    }
}

/// A sent message's files, as cards at the column's right. A card opens its file in this computer's app for it; its
/// menu opens it, shows it in its folder, or copies its path (the one way to a file on a server's session).
pub(super) fn sent_files(id: &str, files: &[SentFile], palette: Palette) -> Div {
    h_flex()
        .w_full()
        .flex_wrap()
        .justify_end()
        .gap(px(6.))
        .children(files.iter().enumerate().map(|(index, file)| {
            let kind = file.kind();
            let name: SharedString = file.name.clone().into();
            let path = PathBuf::from(&file.path);
            let (open, reveal, copy) = (path.clone(), path.clone(), file.path.clone());
            file_card(
                FileCard {
                    id: ElementId::NamedInteger(format!("{id}-file").into(), index as u64),
                    name: name.clone(),
                    label: kind.label.into(),
                    detail: tr(kind.word),
                    thumbnail: None,
                    progress: None,
                },
                None,
                palette,
            )
            .cursor_pointer()
            .hover(|style| style.bg(palette.hover))
            .tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
            .on_click(move |_, _, cx| open_here(&path, false, cx))
            .context_menu(move |menu, _, _| {
                let (open, reveal, copy) = (open.clone(), reveal.clone(), copy.clone());
                menu.item(PopupMenuItem::new(tr("Open")).on_click(move |_, _, cx| open_here(&open, false, cx)))
                    .item(
                        PopupMenuItem::new(tr("Show in folder")).on_click(move |_, _, cx| open_here(&reveal, true, cx)),
                    )
                    .item(
                        PopupMenuItem::new(tr("Copy path"))
                            .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))),
                    )
            })
            .into_any_element()
        }))
}

#[cfg(test)]
mod tests {
    use gpui_kit::prelude::*;
    use gpui_kit::{Context, TestAppContext, Window, WindowAppearance, div, px};

    use crate::palette::{Palette, ThemeChoice};

    /// A sent message as the transcript draws it (`code_view::user_prompt`).
    struct Sent(String);

    impl Render for Sent {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let palette = Palette::for_choice(ThemeChoice::Dark, WindowAppearance::Dark);
            div().w(px(640.)).child(super::super::code_view::user_prompt(
                self.0.clone(),
                Vec::new(),
                None,
                palette,
                None,
            ))
        }
    }

    /// The bug this fixes: the list of paths the agent reads showed in the person's bubble. Now each file is a card
    /// over the bubble, and the bubble holds only what the person wrote.
    #[gpui_kit::test]
    fn a_sent_messages_files_are_cards_and_its_bubble_keeps_only_the_text(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let sent = "What is this?\n\nAttached files (on this session's computer):\n\
                    - \"Proposta_TCC.pdf\": \"/home/a/.local/share/xyz.nexus.desktop/attachments/t_1/b/1-Proposta_TCC.pdf\"\n\
                    - \"README.md\": \"/home/a/.local/share/xyz.nexus.desktop/attachments/t_1/b/2-README.md\"";
        let (view, cx) = cx.add_window_view(|_, _| Sent(sent.into()));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let card = cx.debug_bounds("file-card").expect("a file shows as a card");
        let bubble = cx.debug_bounds("user-bubble").expect("the text shows as a bubble");
        assert!(card.bottom() <= bubble.top(), "the cards stay over the bubble");
        assert!(
            bubble.size.height < px(44.),
            "one line of text, no paths: {:?}",
            bubble.size
        );
        // A message of files only has no empty bubble.
        view.update(cx, |view, cx| {
            view.0 = sent.replacen("What is this?", "", 1);
            cx.notify();
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("file-card").is_some());
        assert!(cx.debug_bounds("user-bubble").is_none());
    }

    #[test]
    fn every_card_word_has_a_translation() {
        let words = [
            "Open",
            "Show in folder",
            "Copy path",
            "Uploading",
            "Images, CSV, JSON, text and Excel files",
            "Up to {count} files · {size} each",
            "Word",
            "Spreadsheet",
            "Slides",
            "Text",
            "Data",
            "Archive",
            "Image",
            "Video",
            "Audio",
            "Code",
            "File",
        ];
        for word in words {
            for (code, _, _) in crate::i18n::LANGUAGES {
                assert!(crate::i18n::has_translation(code, word), "{code}: {word}");
            }
        }
    }
}
