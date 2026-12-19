//! The spring engine (`motion/value.rs`, `hover.rs`, `glide.rs`, `presence.rs`): hover fades, a menu that turns
//! around, a box that grows, a list that reorders, and reduced motion.
//!
//! In the window, press the buttons and point at the rows. A shot shows the settled state, so each story also draws
//! its motion frame by frame: the engine sampled every few milliseconds, with no clock, as a row of bars.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::kit::{Button, Row, Variant};
use nexus_desktop_ui::menu::{menu_box, menu_row};
use nexus_desktop_ui::motion::{self, HoverFade as _, Motion, MotionState, spring};
use nexus_desktop_ui::palette::Palette;

use crate::sheet::{Sheet, cell};
use crate::stage::Stage;

/// A value's path: it starts at `start`, and each event `(ms, target, motion)` sends it somewhere else. Sampled every
/// `every` ms, `count` times. `reduced`: as under reduced motion.
fn path(start: f32, events: &[(u64, f32, Motion)], every: u64, count: usize, reduced: bool) -> Vec<f32> {
    let t0 = Instant::now();
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    let mut state = MotionState::new(start, t0);
    let mut next = 0;
    (0..count as u64)
        .map(|i| {
            let ms = i * every;
            while let Some(&(when, target, motion)) = events.get(next).filter(|event| event.0 <= ms) {
                state.set(target, motion, at(when));
                next += 1;
            }
            state.sample_or_jump(at(ms), reduced).0
        })
        .collect()
}

/// A path as bars, 0 at the base line and 1 at `HEIGHT`. A bar past 1 (a spring that overshoots) stands taller.
fn bars(values: &[f32], p: Palette) -> Div {
    const HEIGHT: f32 = 40.;
    h_flex()
        .items_end()
        .gap(px(2.))
        .h(px(HEIGHT * 1.15))
        .border_b_1()
        .border_color(p.border)
        .children(values.iter().map(|value| {
            div()
                .w(px(6.))
                .h(px((HEIGHT * value.clamp(0., 1.15)).max(1.)))
                .rounded_t(px(2.))
                .bg(p.foreground)
                .opacity(0.35 + 0.65 * value.clamp(0., 1.))
        }))
}

/// A row that answers the pointer with a fill and brighter text.
fn hover_row(id: ElementId, label: &'static str, fade: bool, p: Palette) -> Stateful<Div> {
    let row = div()
        .id(id)
        .w(px(220.))
        .h(px(32.))
        .px(px(8.))
        .flex()
        .items_center()
        .rounded(px(nexus_desktop_ui::tokens::radius::CONTROL))
        .text_color(p.secondary)
        .cursor_pointer()
        .hover(move |style| style.bg(p.hover).text_color(p.foreground))
        .active(|style| style.opacity(nexus_desktop_ui::kit::PRESSED))
        .child(label);
    if fade { row.hover_fade() } else { row }
}

pub fn hover(s: &mut Sheet, _: &mut Window, _: &mut Context<Stage>) {
    let p = s.palette();
    s.states(".hover_fade(): the row's own .hover() and .active() fade", |id| {
        hover_row(id, "Fades in, fades out", true, p).into_any_element()
    });
    s.states("no .hover_fade(): the same row switches in one frame", |id| {
        hover_row(id, "Switches", false, p).into_any_element()
    });
    s.block(
        "run the pointer down both lists",
        h_flex()
            .gap(px(24.))
            .child(
                v_flex()
                    .gap(px(1.))
                    .children((0..6_usize).map(|ix| hover_row(("fade-list", ix).into(), "hover_fade", true, p))),
            )
            .child(
                v_flex()
                    .gap(px(1.))
                    .children((0..6_usize).map(|ix| hover_row(("snap-list", ix).into(), "snap", false, p))),
            ),
    );
    let enter = path(0., &[(0, 1., spring::HOVER_IN.into())], 10, 25, false);
    let leave = path(1., &[(0, 0., spring::HOVER_OUT.into())], 10, 25, false);
    let turn = path(
        0.,
        &[(0, 1., spring::HOVER_IN.into()), (40, 0., spring::HOVER_OUT.into())],
        10,
        25,
        false,
    );
    s.row(
        "the fill, every 10 ms for 250 ms",
        [
            cell("pointer in: HOVER_IN", bars(&enter, p)),
            cell("pointer out: HOVER_OUT", bars(&leave, p)),
            cell("in, then out after 40 ms: turns around", bars(&turn, p)),
        ],
    );
}

pub fn menu_interrupt(s: &mut Sheet, _: &mut Window, cx: &mut Context<Stage>) {
    let p = s.palette();
    // Open at first, so a shot shows the menu.
    let open = s.keep("open", || Rc::new(Cell::new(true)));
    let toggle = {
        let open = open.clone();
        cx.listener(move |_, _, _, cx| {
            open.set(!open.get());
            cx.notify();
        })
    };
    let blink = {
        let open = open.clone();
        cx.listener(move |_, _, _, cx| {
            open.set(true);
            cx.notify();
            let open = open.clone();
            cx.spawn(async move |stage, cx| {
                cx.background_executor().timer(Duration::from_millis(80)).await;
                open.set(false);
                stage.update(cx, |_, cx| cx.notify()).ok();
            })
            .detach();
        })
    };
    let menu = motion::presence("interrupt-menu", open.get(), cx).map(|phase| {
        phase.menu(
            "interrupt-menu",
            -6.,
            menu_box("interrupt-menu-box", 220., p)
                .child(menu_row("a", "Opus".into(), None, true, p))
                .child(menu_row("b", "Sonnet".into(), None, false, p)),
        )
    });
    s.block(
        "presence: close half way and it turns around from where it is, with no blink",
        v_flex()
            .gap(px(8.))
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        Button::new("interrupt-blink", Variant::Secondary, "Open, close after 80 ms")
                            .on_click(blink)
                            .render(p),
                    )
                    .child(
                        Button::new(
                            "interrupt-toggle",
                            Variant::Ghost,
                            if open.get() { "Close" } else { "Open" },
                        )
                        .on_click(toggle)
                        .render(p),
                    ),
            )
            .child(div().h(px(96.)).children(menu)),
    );
    let full = path(
        0.,
        &[(0, 1., spring::UI.into()), (200, 0., spring::EXIT.into())],
        10,
        30,
        false,
    );
    let cut = path(
        0.,
        &[(0, 1., spring::UI.into()), (80, 0., spring::EXIT.into())],
        10,
        30,
        false,
    );
    s.row(
        "the menu's progress, every 10 ms for 300 ms",
        [
            cell("open, close at 200 ms (UI, then EXIT)", bars(&full, p)),
            cell("open, close at 80 ms", bars(&cut, p)),
        ],
    );
}

pub fn fit(s: &mut Sheet, _: &mut Window, cx: &mut Context<Stage>) {
    let p = s.palette();
    let lines = s.keep("lines", || Rc::new(Cell::new(1_usize)));
    let change = |by: isize| {
        let lines = lines.clone();
        cx.listener(move |_, _, _, cx| {
            lines.set(lines.get().saturating_add_signed(by).clamp(1, 5));
            cx.notify();
        })
    };
    let (more, fewer) = (change(1), change(-1));
    let count = lines.get();
    s.block(
        "fit: the box springs to its content's height (PANEL)",
        v_flex()
            .gap(px(8.))
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        Button::new("fit-more", Variant::Secondary, "Add a line")
                            .disabled(count >= 5)
                            .on_click(more)
                            .render(p),
                    )
                    .child(
                        Button::new("fit-fewer", Variant::Secondary, "Remove a line")
                            .disabled(count <= 1)
                            .on_click(fewer)
                            .render(p),
                    ),
            )
            .child(
                div()
                    .w(px(320.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(p.border)
                    .child(motion::fit(
                        "fit-box",
                        v_flex().p(px(10.)).gap(px(4.)).children(
                            (1..=count).map(|line| div().text_color(p.secondary).child(format!("Line {line}"))),
                        ),
                    )),
            ),
    );
    let grow = path(0., &[(0, 1., spring::PANEL.into())], 15, 25, false);
    let typing = path(0., &[(0, 1., spring::UI.into())], 15, 25, false);
    s.row(
        "the height, every 15 ms for 375 ms",
        [
            cell("fit's default: PANEL", bars(&grow, p)),
            cell("the composer: UI", bars(&typing, p)),
        ],
    );
}

pub fn glide(s: &mut Sheet, _: &mut Window, cx: &mut Context<Stage>) {
    let p = s.palette();
    let order = s.keep("order", || Rc::new(RefCell::new(vec![1_u32, 2, 3, 4, 5])));
    let next = s.keep("next", || Rc::new(Cell::new(6_u32)));
    let act = |what: fn(&mut Vec<u32>, &Cell<u32>)| {
        let (order, next) = (order.clone(), next.clone());
        cx.listener(move |_, _, _, cx| {
            what(&mut order.borrow_mut(), &next);
            cx.notify();
        })
    };
    let to_top = act(|order, _| order.rotate_right(1));
    let add = act(|order, next| {
        order.insert(0, next.get());
        next.set(next.get() + 1);
    });
    let remove = act(|order, _| {
        if order.len() > 1 {
            order.remove(0);
        }
    });
    let items: Vec<(u32, u32)> = order.borrow().iter().map(|&id| (id, id)).collect();
    let rows = motion::keyed("glide-list", items, cx)
        .into_iter()
        .map(|(id, _, phase)| {
            let row = Row::new(("glide-row", id as usize))
                .render(p)
                .child(format!("Session {id}"));
            phase.row(("glide-fold", id as usize), motion::glide(("glide", id as usize), row))
        });
    s.block(
        "glide + keyed: rows glide to their new place; an added or removed row folds",
        v_flex()
            .gap(px(8.))
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        Button::new("glide-top", Variant::Secondary, "Move the last to the top")
                            .on_click(to_top)
                            .render(p),
                    )
                    .child(
                        Button::new("glide-add", Variant::Secondary, "Add at the top")
                            .on_click(add)
                            .render(p),
                    )
                    .child(
                        Button::new("glide-remove", Variant::Ghost, "Remove the top")
                            .on_click(remove)
                            .render(p),
                    ),
            )
            .child(
                v_flex()
                    .w(px(260.))
                    .p(px(8.))
                    .rounded(px(10.))
                    .bg(p.sidebar)
                    .children(rows),
            ),
    );
    let travel = path(1., &[(0, 0., spring::PANEL.into())], 15, 25, false);
    s.row(
        "a row's offset back to its place, every 15 ms for 375 ms",
        [cell("glide's default: PANEL", bars(&travel, p))],
    );
}

pub fn reduced(s: &mut Sheet, _: &mut Window, cx: &mut Context<Stage>) {
    let p = s.palette();
    let reduced = cx.reduce_motion();
    let toggle = cx.listener(move |_, _, window, cx| {
        cx.set_reduce_motion(!reduced);
        window.refresh();
        cx.notify();
    });
    s.block(
        "reduced motion: every story follows it while it is on",
        h_flex()
            .gap(px(12.))
            .child(
                Button::new(
                    "reduced-toggle",
                    if reduced { Variant::Primary } else { Variant::Secondary },
                    if reduced {
                        "Reduced motion: on"
                    } else {
                        "Reduced motion: off"
                    },
                )
                .on_click(toggle)
                .render(p),
            )
            .child(
                div()
                    .text_color(p.muted)
                    .child("Values jump to their end. Loops hold still. No frame is asked for."),
            ),
    );
    s.states("a hover fade with the setting above", |id| {
        hover_row(id, "Point at me", true, p).into_any_element()
    });
    let on = path(0., &[(0, 1., spring::UI.into())], 10, 25, true);
    let off = path(0., &[(0, 1., spring::UI.into())], 10, 25, false);
    s.row(
        "a menu opening, every 10 ms for 250 ms",
        [cell("motion on", bars(&off, p)), cell("reduced motion", bars(&on, p))],
    );
}
