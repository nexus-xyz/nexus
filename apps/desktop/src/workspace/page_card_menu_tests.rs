use super::card_actions;
use crate::frost::Transparency;
use crate::library::{Action, Lists};
use crate::palette::Palette;
use gpui_kit::prelude::*;
use gpui_kit::{Context, IntoElement, Render, TestAppContext, Window, div, px};
use serde_json::json;

/// More on your shared page lists its rows by group: open it, link to it, its file. It never ends access.
#[test]
fn more_lists_its_rows_in_their_groups() {
    let share = json!({ "artifacts": [{ "id": "art_1", "kind": "page", "pageId": "pag_1", "mine": true,
        "url": "/app/acme/artifacts/art_1" }] });
    let pages = json!({ "pages": [{ "id": "pag_1", "title": "Plan" }] });
    let lists = Lists::from_responses(&json!({}), &share, Some(&pages), None);
    let row = lists.item_for(None, Some("pag_1")).expect("your page");
    assert_eq!(
        card_actions(row, true),
        [Action::Browser, Action::Reference, Action::Versions],
        "open it, then its file; no Copy link without a link"
    );
}

/// Before the Library has the page, the menu shows its usual rows, Open in browser first, and says why the rest wait.
#[test]
fn before_the_library_has_the_page_the_rows_wait_with_a_reason() {
    assert_eq!(super::WAITING[0], Action::Browser, "the one row that works comes first");
    assert!(super::WAITING.len() > 1, "never a menu of one row");
    assert_eq!(super::waiting_line(true, false), "Reading your Library…");
    assert_eq!(
        super::waiting_line(true, true),
        "Reading your Library…",
        "a new read is under way"
    );
    assert!(super::waiting_line(false, true).starts_with("Couldn't read your Library."));
    assert!(super::waiting_line(false, false).starts_with("Not in your Library yet."));
}

/// The groups run open it, link to it, its file, then what ends it.
#[test]
fn the_groups_run_from_opening_to_ending() {
    use Action::*;
    let order: Vec<u8> = [Browser, Reference, Copy, Access, Versions, Export, Delete]
        .map(Action::group)
        .to_vec();
    assert_eq!(order, [0, 0, 1, 1, 2, 2, 3]);
}

struct Menu {
    palette: Palette,
}

impl Render for Menu {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().p(px(20.)).child(
            super::glass_menu_box("menu", 240., self.palette)
                .debug_selector(|| "menu".into())
                .child(div().h(px(30.))),
        )
    }
}

/// The menu follows the floating ground: glass on a see-through window, in light and dark, a solid fill on an opaque
/// one.
#[gpui_kit::test]
fn the_menu_lies_on_glass_only_on_a_see_through_window(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    for dark in [false, true] {
        for (palette, glass) in [
            (Palette::solid_for(dark), false),
            (Palette::solid_for(dark).frosted(Transparency::Frost), true),
            (Palette::solid_for(dark).frosted(Transparency::Glass), true),
        ] {
            let (_, cx) = cx.add_window_view(|_, _| Menu { palette });
            cx.run_until_parked();
            let menu = cx.debug_bounds("menu").expect("the menu is drawn");
            assert_eq!(menu.size.width, px(240.));
            assert_eq!(
                cx.debug_bounds("floating-glass").is_some(),
                glass,
                "dark {dark}, glass {glass}"
            );
        }
    }
}
