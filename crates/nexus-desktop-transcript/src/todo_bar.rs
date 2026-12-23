//! The agent's plan (its to-do list) above the composer, and one step of it.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::glass::FloatingGround;
use nexus_desktop_ui::motion;
use nexus_desktop_ui::palette::Palette;

use crate::code_blocks::{Todo, TodoStatus};

/// One step of a plan: done steps dim, the step in progress stands out. The dock's plan and a subsession's block
/// (`subsession_card/view.rs`) draw the same row.
pub fn todo_row(todo: &Todo, palette: Palette) -> Div {
    let (icon, color, weight) = match todo.status {
        TodoStatus::Completed => (Lucide::CircleCheck, palette.muted, FontWeight::NORMAL),
        TodoStatus::InProgress => (Lucide::CircleDot, palette.foreground, FontWeight::MEDIUM),
        TodoStatus::Pending => (Lucide::Circle, palette.foreground, FontWeight::NORMAL),
    };
    let mark = if todo.status == TodoStatus::InProgress {
        palette.foreground
    } else {
        palette.faint
    };
    h_flex()
        .min_h(px(30.))
        .px(px(8.))
        .gap(px(8.))
        .text_size(px(13.))
        .text_color(color)
        .font_weight(weight)
        .child(Icon::new(icon).size(px(14.)).text_color(mark))
        .child(div().min_w(px(0.)).child(todo.content.clone()))
}

/// The agent's plan above the composer: a 28 chip, "2 of 5 done" and, faint,
/// what it does now; a click opens the whole plan in a box over the chip: done steps checked and muted, the current
/// one dotted and medium, the rest hollow.
pub fn todo_bar(
    todos: &[Todo],
    open: bool,
    palette: Palette,
    toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let done = todos.iter().filter(|todo| todo.status == TodoStatus::Completed).count();
    let now = todos
        .iter()
        .find(|todo| todo.status == TodoStatus::InProgress)
        .map(|todo| todo.active_form.clone().unwrap_or_else(|| todo.content.clone()));
    let chip = h_flex()
        .id("todo-bar")
        .debug_selector(|| "todo-bar".into())
        .flex_none()
        .max_w_full()
        .min_w(px(0.))
        .h(px(28.))
        .px(px(8.))
        .gap(px(6.))
        .rounded(px(6.))
        .bg(if open { palette.selected } else { palette.hover })
        .text_size(px(13.))
        .line_height(px(18.))
        .cursor_pointer()
        .hover(|style| style.bg(palette.selected))
        .on_click(toggle)
        .child(Icon::new(Lucide::ListChecks).size(px(14.)).text_color(palette.icon))
        .child(
            div()
                .flex_none()
                .text_color(palette.foreground)
                .child(format!("{done} of {} done", todos.len())),
        )
        .children(now.map(|now| div().min_w(px(0.)).truncate().text_color(palette.faint).child(now)));
    let list = todos.iter().map(|todo| todo_row(todo, palette));
    // The plan opens over its chip in the layout: its height grows from the chip and folds back into it as it fades
    // (`motion::reveal`), so what sits above it slides instead of jumping. The 8px under it is its own, to fold with it.
    v_flex()
        .w_full()
        .child(motion::reveal(
            "todo-list-area",
            open,
            Some(
                div()
                    .pb(px(8.))
                    .child(
                        v_flex()
                            .id("todo-list")
                            .w(px(360.))
                            .max_w_full()
                            .max_h(px(320.))
                            .overflow_y_scroll()
                            .p(px(4.))
                            .rounded(px(10.))
                            .floating_scroll_ground(10., palette.menu, &palette)
                            .border_1()
                            .border_color(palette.border)
                            .shadow(palette.pop_shadow(palette.pop_ring()))
                            .child(
                                div()
                                    .h(px(24.))
                                    .px(px(8.))
                                    .flex()
                                    .items_center()
                                    .text_size(px(12.))
                                    .text_color(palette.faint)
                                    .child(format!("Plan · {done} of {} done", todos.len())),
                            )
                            .children(list),
                    )
                    .into_any_element(),
            ),
        ))
        .child(h_flex().w_full().child(chip))
}
