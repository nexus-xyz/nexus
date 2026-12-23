//! Native tiles for the personal catalog. Measure the Settings column, not the window.

use super::*;

const RADIUS: f32 = 15.;

fn columns(width: Pixels) -> u16 {
    if width >= px(852.) {
        3
    } else if width >= px(557.) {
        2
    } else {
        1
    }
}

impl ConnectorsPage {
    pub(super) fn measure_column(&self, cx: &Context<Self>) -> AnyElement {
        let page = cx.weak_entity();
        let current = self.columns;
        canvas(
            move |bounds, _, cx| {
                let next = columns(bounds.size.width);
                if current != next {
                    cx.defer(move |cx| {
                        page.update(cx, |page, cx| {
                            page.columns = next;
                            cx.notify();
                        })
                        .ok();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
        .size_full()
        .into_any_element()
    }

    pub(super) fn render_grid(&self, cards: &[&Card], rights: Rights, palette: Palette, cx: &mut Context<Self>) -> Div {
        let mut grid = div().grid().grid_cols(self.columns).w_full().gap(px(13.));
        for row in cards.chunks(self.columns as usize) {
            for card in row {
                let tile = self.tile(card, rights, palette, cx);
                let block = match row_anchor(&card.connector.name) {
                    Some(anchor) => self
                        .ctx
                        .settings_fields
                        .card_block_field(anchor, tile, None, RADIUS, cx),
                    None => div().min_w_0().child(tile),
                };
                grid = grid.child(block);
            }
            if let Some(card) = row.iter().find(|card| self.open.as_ref() == Some(&card.connector.name)) {
                grid = grid.child(
                    div()
                        .col_span_full()
                        .rounded(px(RADIUS))
                        .bg(palette.raised)
                        .pt(px(16.))
                        .child(self.render_mine_details(card, rights, palette, cx)),
                );
            }
        }
        grid
    }

    fn tile(&self, card: &Card, rights: Rights, palette: Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let selected = self.open.as_ref() == Some(&card.connector.name);
        let toggle = card.clone();
        let id = SharedString::from(format!("connector-{}", card.connector.name));
        let base = ui::focusable(v_flex().id(id), palette)
            .size_full()
            .min_w_0()
            .rounded(px(RADIUS))
            .border_1()
            .border_color(palette.border)
            .bg(palette.raised)
            .when(selected, |tile| tile.bg(palette.selected))
            .hover(|style| style.bg(palette.hover))
            .active(|style| style.opacity(0.85))
            .px(px(18.))
            .pt(px(18.))
            .pb(px(15.))
            .gap(px(12.))
            .cursor_pointer()
            .aria_label(card.name.clone())
            .on_click(cx.listener(move |page, _, window, cx| page.toggle(&toggle, window, cx)));
        let title = div()
            .min_w_0()
            .truncate()
            .text_size(px(15.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(palette.strong)
            .child(card.name.clone());
        let header = h_flex().gap(px(12.)).child(mark(card, palette));
        let group = shelf(card, rights);
        if group == Some(Shelf::Connected)
            && let Some(state) = row_status(card, rights)
        {
            let ok = state.tone == Tone::On;
            let color = tone_color(state.tone, palette);
            let subtitle = match card.mine.as_slice() {
                [one] if ok => one.name.clone(),
                _ => state.label,
            };
            return base.min_h(px(88.)).justify_center().child(
                header
                    .child(
                        v_flex().min_w_0().flex_1().gap(px(3.)).child(title).child(
                            div()
                                .text_size(px(12.5))
                                .text_color(if ok { palette.muted } else { color })
                                .truncate()
                                .child(subtitle),
                        ),
                    )
                    .child(
                        h_flex()
                            .flex_none()
                            .size(px(21.))
                            .rounded_full()
                            .justify_center()
                            .bg(color.opacity(0.14))
                            .child(ui::icon(if ok { Lucide::Check } else { Lucide::CircleAlert }, color)),
                    ),
            );
        }
        let action = match group {
            Some(Shelf::Ready) if card.connector.oauth || card.connector.keyed => "Connect",
            Some(Shelf::Unavailable) => "Request access",
            Some(Shelf::Preview) => "Preview",
            _ => "View details",
        };
        let category = card.connector.category.clone().unwrap_or_default();
        base.min_h(px(157.))
            .child(header.child(title))
            .child(
                div()
                    .text_size(px(13.5))
                    .line_height(px(20.))
                    .text_color(palette.muted)
                    .child(card.line.clone()),
            )
            .child(
                h_flex()
                    .mt_auto()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(palette.faint)
                            .child(category),
                    )
                    .child(
                        h_flex()
                            .flex_none()
                            .gap(px(3.))
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.strong)
                            .child(action)
                            .child(ui::icon(Lucide::ChevronRight, palette.icon)),
                    ),
            )
    }
}

fn mark(card: &Card, palette: Palette) -> AnyElement {
    match view::service_mark(&card.connector.name) {
        Some((path, color)) => svg()
            .path(path)
            .size(px(31.))
            .flex_none()
            .text_color(color.unwrap_or(palette.strong))
            .into_any_element(),
        None => ui::letter_tile(&card.name, palette)
            .size(px(31.))
            .text_size(px(15.))
            .into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::columns;
    use gpui_kit::px;

    #[test]
    fn narrow_columns_leave_space_for_a_service_and_its_action() {
        for (width, count) in [
            (272., 1),
            (342., 1),
            (543., 1),
            (544., 1),
            (556., 1),
            (557., 2),
            (851., 2),
            (852., 3),
            (984., 3),
        ] {
            assert_eq!(columns(px(width)), count);
        }
    }
}
