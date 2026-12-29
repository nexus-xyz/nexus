//! The same window-wide viewer serves the channel and the thread.
use super::*;
use crate::media::{Content, Viewer};

fn display_size(width: u32, height: u32, viewport: Size<Pixels>, zoom: u8) -> Size<Pixels> {
    let fit = (f32::from(viewport.width) / width as f32).min(f32::from(viewport.height) / height as f32);
    let scale = fit.min(1.) * f32::from(zoom);
    size(px(width as f32 * scale), px(height as f32 * scale))
}

impl Channels {
    pub(super) fn media_view(&self, window: &mut Window, p: Palette, cx: &Context<Self>) -> Option<AnyElement> {
        let view = self.media.as_ref()?;
        let bounds = window.viewport_size();
        let area = size(bounds.width, (bounds.height - px(tokens::HEAD)).max(px(1.)));
        let header = self.media_header(view, bounds.width, p, cx);
        let content = match &view.content {
            Content::Loading => label("Loading…", p).into_any_element(),
            Content::Failed => v_flex()
                .items_center()
                .gap(px(12.))
                .child(label("This file couldn’t open. Try again or download it.", p))
                .child(
                    action("media-retry", "Try again", p).on_click(cx.listener(|this, _, w, cx| {
                        this.step_media(0, w, cx);
                    })),
                )
                .into_any_element(),
            Content::Player(player) => div()
                .size_full()
                .debug_selector(|| "board-video-player".into())
                .child(player.clone())
                .into_any_element(),
            Content::Still(image, width, height) => {
                let shown = display_size(*width, *height, area, view.zoom);
                div()
                    .id(SharedString::from(format!("media-scroll-{}", view.current().id)))
                    .size_full()
                    .overflow_scroll()
                    .child(
                        h_flex()
                            .w(area.width.max(shown.width))
                            .h(area.height.max(shown.height))
                            .id("media-backdrop")
                            .flex_none()
                            .justify_center()
                            .on_click(cx.listener(|this, _, w, cx| this.close_media(w, cx)))
                            .child(
                                div()
                                    .id("media-still")
                                    .debug_selector(|| "board-media-image".into())
                                    .w(shown.width)
                                    .h(shown.height)
                                    .flex_none()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        let reset = this.media.as_ref().is_some_and(|v| v.zoom != 1);
                                        this.zoom_media(if reset { 0 } else { 1 }, cx);
                                    }))
                                    .child(img(image.clone()).size_full().object_fit(ObjectFit::Contain)),
                            ),
                    )
                    .into_any_element()
            }
        };
        let stage = v_flex()
            .id("channel-media")
            .track_focus(&view.focus)
            .occlude()
            .w(bounds.width)
            .h(bounds.height)
            .bg(p.background)
            .text_color(p.foreground)
            .overflow_hidden()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, w, cx| {
                if this.media_key(&event.keystroke, w, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(header)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .justify_center()
                    .overflow_hidden()
                    .child(content),
            );
        Some(
            deferred(
                anchored()
                    .position(point(px(0.), px(0.)))
                    .anchor(Anchor::TopLeft)
                    .child(stage),
            )
            .with_priority(4)
            .into_any_element(),
        )
    }

    fn media_header(&self, view: &Viewer, width: Pixels, p: Palette, cx: &Context<Self>) -> Div {
        let file = view.current();
        let attachment = file.clone();
        let name = download::save_name(&file.name).to_owned();
        let narrow = width < px(520.);
        h_flex()
            .w_full()
            .h(px(tokens::HEAD))
            .flex_none()
            .px(px(8.))
            .gap(px(4.))
            .border_b_1()
            .border_color(p.control_ring(false))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(name),
            )
            .when(view.files.len() > 1, |bar| {
                bar.child(
                    tool("media-prev", Lucide::ChevronLeft, "Previous attachment", p)
                        .debug_selector(|| "board-media-prev".into())
                        .when(view.index == 0, |el| el.opacity(0.35).cursor_default())
                        .on_click(cx.listener(|this, _, w, cx| this.step_media(-1, w, cx))),
                )
                .child(label(format!("{} / {}", view.index + 1, view.files.len()), p).flex_none())
                .child(
                    tool("media-next", Lucide::ChevronRight, "Next attachment", p)
                        .debug_selector(|| "board-media-next".into())
                        .when(view.index + 1 == view.files.len(), |el| {
                            el.opacity(0.35).cursor_default()
                        })
                        .on_click(cx.listener(|this, _, w, cx| this.step_media(1, w, cx))),
                )
            })
            // Keep the previous and next buttons in place while a still decodes.
            .when(
                matches!(crate::media::kind(file), Some(crate::media::Kind::Image(_))),
                |bar| {
                    bar.child(
                        tool("media-less", Lucide::Minus, "Zoom out", p)
                            .when(view.zoom <= 1, |el| el.opacity(0.35).cursor_default())
                            .on_click(cx.listener(|this, _, _, cx| this.zoom_media(-1, cx))),
                    )
                    .when(!narrow, |bar| {
                        bar.child(
                            action("media-fit", "Fit", p)
                                .debug_selector(|| "board-media-fit".into())
                                .on_click(cx.listener(|this, _, _, cx| this.zoom_media(0, cx))),
                        )
                    })
                    .child(
                        tool("media-more", Lucide::Plus, "Zoom in", p)
                            .debug_selector(|| "board-media-zoom".into())
                            .when(view.zoom >= 8, |el| el.opacity(0.35).cursor_default())
                            .on_click(cx.listener(|this, _, _, cx| this.zoom_media(1, cx))),
                    )
                },
            )
            .child(
                tool("media-download", Lucide::Download, "Download", p)
                    .debug_selector(|| "board-media-download".into())
                    .on_click(cx.listener(move |this, _, _, cx| this.download(attachment.clone(), cx))),
            )
            .child(
                tool("media-close", Lucide::X, "Close viewer", p)
                    .debug_selector(|| "board-media-close".into())
                    .on_click(cx.listener(|this, _, w, cx| this.close_media(w, cx))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{display_size, px, size};
    #[test]
    fn fit_preserves_shape_and_zoom_allows_scrolling_past_the_viewport() {
        let area = size(px(640.), px(480.));
        assert_eq!(display_size(1920, 960, area, 1), size(px(640.), px(320.)));
        assert_eq!(display_size(320, 960, area, 1), size(px(160.), px(480.)));
        assert_eq!(display_size(1920, 960, area, 2), size(px(1280.), px(640.)));
        assert_eq!(display_size(32, 64, area, 1), size(px(32.), px(64.)));
    }
}
