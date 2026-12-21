// GPUI's `reuse_in_parent_draw` (a Nexus patch in `vendor/gpui-pre/src/view.rs`) is tested here: the vendored copy
// omits upstream's test fixtures, so its own tests do not build.
//
// A row reuses its frame while the view around it draws again. When that parent was reused whole in the frame before,
// the parent's output moved to new places in the frame, and the row's saved places must move with it.
use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, Modifiers, MouseButton, ParentElement as _,
    Render, StyleRefinement, Styled as _, TestAppContext, VisualTestContext, Window, div, px,
};

/// Draws first: one line of text and one box for each of its `lines`.
struct Side {
    lines: usize,
}

impl Render for Side {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children((0..self.lines).map(|ix| {
            div()
                .id(ix)
                .h(px(10.))
                .on_mouse_down(MouseButton::Left, |_, _, _| {})
                .child(format!("side {ix}"))
        }))
    }
}

/// Draws after `Side`, again each time it is notified, around a row that reuses its frame.
struct Main {
    version: usize,
    row: Entity<Row>,
}

impl Render for Main {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(
                self.row
                    .clone()
                    .cached(StyleRefinement::default().w(px(100.)).h(px(20.)))
                    .reuse_in_parent_draw(),
            )
            .child(format!("main {}", self.version))
    }
}

struct Row {
    renders: usize,
    pressed: Rc<Cell<usize>>,
}

impl Render for Row {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        let pressed = self.pressed.clone();
        div()
            .id("row")
            .debug_selector(|| "row".into())
            .size_full()
            .on_mouse_down(MouseButton::Left, move |_, _, _| pressed.set(pressed.get() + 1))
            .child("first row line")
            .child("second row line")
    }
}

struct Root {
    side: Entity<Side>,
    main: Entity<Main>,
}

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let column = StyleRefinement::default().w(px(100.)).h(px(100.));
        div()
            .size_full()
            .child(self.side.clone().cached(column.clone()))
            .child(self.main.clone().cached(column))
    }
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn a_reused_row_keeps_its_frame_after_its_parent_was_reused_whole(cx: &mut TestAppContext) {
    let pressed = Rc::new(Cell::new(0));
    let row = cx.new(|_| Row {
        renders: 0,
        pressed: pressed.clone(),
    });
    let side = cx.new(|_| Side { lines: 3 });
    let main = cx.new(|_| Main {
        version: 0,
        row: row.clone(),
    });
    let (_, cx) = cx.add_window_view({
        let (side, main) = (side.clone(), main.clone());
        move |_, _| Root { side, main }
    });
    draw(cx);
    let row_bounds = cx.debug_bounds("row").expect("the row is drawn");

    let redraw_main = |cx: &mut VisualTestContext| {
        main.update(cx, |main, cx| {
            main.version += 1;
            cx.notify();
        });
        draw(cx);
    };
    redraw_main(cx);
    // Side draws fewer, then more, lines before Main, which is reused whole. Then Main draws again around the row.
    // Fewer lines moved the row's text past the end of the frame's list (a panic); more moved it onto Side's.
    let renders = |cx: &mut VisualTestContext| row.read_with(cx, |row, _| row.renders);
    for lines in [1, 6, 2] {
        let before = renders(cx);
        side.update(cx, |side, cx| {
            side.lines = lines;
            cx.notify();
        });
        draw(cx);
        redraw_main(cx);
        redraw_main(cx);
        assert_eq!(renders(cx), before, "the row reuses its frame after {lines} side lines");
        assert_eq!(cx.debug_bounds("row"), Some(row_bounds), "after {lines} side lines");
        // A press draws every view again, so it comes after the count.
        let pressed_before = pressed.get();
        cx.simulate_mouse_move(row_bounds.center(), None, Modifiers::none());
        cx.simulate_mouse_down(row_bounds.center(), MouseButton::Left, Modifiers::none());
        draw(cx);
        assert_eq!(
            pressed.get(),
            pressed_before + 1,
            "the row takes its own press after {lines} side lines"
        );
    }
}
