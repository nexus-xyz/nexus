//! PROTOTYPE, never merged: the notes prototype in the real reader, drawn headless on Metal on the real book. Each test
//! is ignored; run with `--ignored --nocapture --test-threads=1`. Renders and timings go to the measure module's `out`.

use std::sync::Arc;
use std::time::Instant;

use ::gpui::{HeadlessAppContext, size};
use gpui_kit::{
    AppContext as _, Entity, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput,
    WindowAppearance, point, px,
};

use super::pdf_notes_measure::out;
use super::{Body, FileView, FileViewState, ReadMode, State};
use crate::palette::Palette;
use crate::pdf_layout::{Spot, Zoom};
use crate::pdf_reading::Reading;
use crate::pdf_theme::Theme;

struct Shot {
    cx: HeadlessAppContext,
    window: gpui_kit::AnyWindowHandle,
    view: Entity<FileView>,
}

fn open(width: f32, height: f32, reading: Reading) -> Shot {
    let mut cx = HeadlessAppContext::with_platform(
        Arc::new(gpui_apple::AppleTextSystem::new()),
        Arc::new(crate::ui::assets::Assets),
        || {
            Ok(Some(
                Box::new(gpui_apple::metal_renderer::MetalHeadlessRenderer::new()?),
            ))
        },
    );
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        cx.set_global(crate::pages::Theme(Palette::for_choice(
            crate::palette::ThemeChoice::Dark,
            WindowAppearance::Dark,
        )))
    });
    let file = super::pdf_notes_measure::book_path();
    let mut active = None;
    let window = cx
        .open_window(size(px(width), px(height)), |window, cx| {
            let view = cx.new(|cx| {
                FileView::restore(
                    crate::Place::Here(Ok(crate::code::SessionFolder {
                        path: file.parent().unwrap().into(),
                        base: None,
                    })),
                    FileViewState {
                        path: file.file_name().unwrap().to_str().unwrap().to_string(),
                        pdf: Some(reading),
                        ..Default::default()
                    },
                    Arc::new(|| true),
                    window,
                    cx,
                )
            });
            active = Some(view.clone());
            cx.new(|cx| gpui_kit::component::Root::new(view, window, cx))
        })
        .unwrap();
    let mut shot = Shot {
        cx,
        window: window.into(),
        view: active.unwrap(),
    };
    shot.frames(14);
    shot
}

impl Shot {
    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.cx.run_until_parked();
            self.cx
                .update_window(self.window, |_, window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                })
                .unwrap();
        }
    }

    /// Let tweens (the peek's fade) finish: wait past them and draw again.
    fn settle(&mut self) {
        for _ in 0..3 {
            std::thread::sleep(std::time::Duration::from_millis(120));
            self.frames(1);
        }
    }

    fn proto(&mut self, change: impl FnOnce(&mut super::pdf_notes_proto::Proto)) {
        self.cx.update(|cx| {
            self.view.update(cx, |view, cx| {
                if let Some(canvas) = view.proto_canvas() {
                    change(&mut canvas.proto);
                }
                cx.notify();
            })
        });
    }

    fn save(&mut self, name: &str) {
        let path = out(&format!("{name}.png"));
        self.cx.capture_screenshot(self.window).unwrap().save(&path).unwrap();
        eprintln!("saved {}", path.display());
    }

    /// A point of page `page` (from 0, points) in window pixels.
    fn on_page(&mut self, page: usize, x: f32, y: f32) -> gpui_kit::Point<gpui_kit::Pixels> {
        self.cx.update(|cx| {
            let view = self.view.read(cx);
            let State::Ready {
                body: Body::Pdf(pdf), ..
            } = &view.state
            else {
                panic!("a PDF")
            };
            let canvas = pdf.canvas.as_ref().unwrap();
            let placed = canvas.layout.as_ref().unwrap();
            let bounds = canvas.view.get().unwrap();
            let (sx, sy) = canvas.scrolled();
            let (dx, dy) = placed.place(page, x, y);
            point(bounds.origin.x + px(dx - sx), bounds.origin.y + px(dy - sy))
        })
    }
}

fn reading(page: usize, down: f32, zoom: Zoom, mode: ReadMode, theme: Theme) -> Reading {
    Reading {
        spot: Spot { page, down },
        zoom,
        mode,
        theme,
        ..Reading::default()
    }
}

/// The mock's board on the real book: a Book spread at 58%, flags behind and ahead, a working note with ink, a peeked
/// note, a lifted note's outline with the note on the desk, a loose note; then the same in each theme and narrow.
#[test]
#[ignore]
fn proto_capture_boards() {
    for theme in Theme::ALL {
        let mut shot = open(1240., 860., reading(76, 0.0, Zoom::Scale(0.58), ReadMode::Book, theme));
        shot.save(&format!("book58-{}-rest", theme.name().to_lowercase()));
        shot.proto(|p| p.hovered = Some(0));
        shot.settle();
        shot.save(&format!("book58-{}-peek", theme.name().to_lowercase()));
    }
    let mut shot = open(
        1240.,
        860.,
        reading(76, 0.0, Zoom::Scale(0.58), ReadMode::Book, Theme::Light),
    );
    shot.proto(|p| p.alt = true);
    shot.settle();
    shot.save("book58-light-alt-all");
    shot.proto(|p| {
        p.alt = false;
        p.editing = Some(1);
    });
    shot.settle();
    shot.save("book58-light-editing");
    shot.proto(|p| {
        p.editing = None;
        p.flag_hover = p.notes.iter().find(|n| n.page.is_some_and(|pg| pg > 80)).map(|n| n.id);
    });
    shot.frames(2);
    shot.save("book58-light-flag-preview");
    // Continuous at Fit width, 720 and 380 wide.
    let mut shot = open(
        720.,
        860.,
        reading(76, 0.2, Zoom::FitWidth, ReadMode::Continuous, Theme::Light),
    );
    shot.save("cont720-fit-light");
    let mut shot = open(
        380.,
        860.,
        reading(76, 0.2, Zoom::FitWidth, ReadMode::Continuous, Theme::Light),
    );
    shot.save("cont380-fit-light");
    shot.proto(|p| p.desk_open = true);
    shot.frames(2);
    shot.save("cont380-fit-light-desk-open");
    let mut shot = open(
        1200.,
        860.,
        reading(76, 0.2, Zoom::Scale(1.), ReadMode::Continuous, Theme::Light),
    );
    shot.save("cont1200-100-light");
}

/// Ten notes on one page, seen from a page after it: how their flags stack.
#[test]
#[ignore]
fn proto_capture_crowded() {
    // SAFETY-free: a variable the prototype reads when it makes its notes.
    unsafe { std::env::set_var("PDF_NOTES_CROWD", "1") };
    let mut shot = open(
        1240.,
        860.,
        reading(124, 0.0, Zoom::Scale(0.58), ReadMode::Book, Theme::Light),
    );
    shot.save("book58-crowded");
    let mut shot = open(
        720.,
        860.,
        reading(124, 0.1, Zoom::FitWidth, ReadMode::Continuous, Theme::Light),
    );
    shot.save("cont720-crowded");
}

/// Pointer event to pixels with the pen, on a page holding 0, 100 or 1000 finished strokes: dispatch a drag move, draw
/// the frame (layout, prepaint, paint: the live stroke and every finished one built), and render it on Metal.
#[test]
#[ignore]
fn proto_ink_latency() {
    let mut report = String::new();
    for (finished, cache) in [(0usize, false), (100, false), (1000, false), (100, true), (1000, true)] {
        let mut shot = open(
            720.,
            860.,
            reading(76, 0.1, Zoom::FitWidth, ReadMode::Continuous, Theme::Light),
        );
        shot.proto(|p| {
            p.pen = true;
            p.cache_ink = cache;
            p.page_ink = (0..finished as u64)
                .map(|seed| {
                    let points = super::pdf_notes_measure::scribble(
                        seed,
                        60,
                        (60. + (seed % 9) as f32 * 50., 120. + (seed % 40) as f32 * 14.),
                        40.,
                    );
                    (75, points.into_iter().map(|(x, y, _)| (x, y)).collect())
                })
                .collect();
        });
        shot.frames(2);
        let start = shot.on_page(75, 100., 420.);
        shot.cx
            .update_window(shot.window, |_, window, cx| {
                window.dispatch_event(
                    PlatformInput::MouseDown(MouseDownEvent {
                        button: MouseButton::Left,
                        position: start,
                        modifiers: Modifiers::default(),
                        click_count: 1,
                        first_mouse: false,
                    }),
                    cx,
                );
                window.draw(cx).clear(cx);
            })
            .unwrap();
        let (mut handle, mut draw, mut render, mut total) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for n in 0..40 {
            let at = point(
                start.x + px(4. * n as f32),
                start.y + px(12. * ((n as f32) * 0.5).sin()),
            );
            let t0 = Instant::now();
            let mut t1 = t0;
            shot.cx
                .update_window(shot.window, |_, window, cx| {
                    window.dispatch_event(
                        PlatformInput::MouseMove(MouseMoveEvent {
                            position: at,
                            pressed_button: Some(MouseButton::Left),
                            modifiers: Modifiers::default(),
                        }),
                        cx,
                    );
                    t1 = Instant::now();
                    window.draw(cx).clear(cx);
                })
                .unwrap();
            let t2 = Instant::now();
            let _ = shot.cx.capture_screenshot(shot.window).unwrap();
            let t3 = Instant::now();
            handle.push((t1 - t0).as_secs_f64() * 1000.);
            draw.push((t2 - t1).as_secs_f64() * 1000.);
            render.push((t3 - t2).as_secs_f64() * 1000.);
            total.push((t3 - t0).as_secs_f64() * 1000.);
        }
        let painted = shot.cx.update(|cx| {
            let view = shot.view.read(cx);
            let State::Ready {
                body: Body::Pdf(pdf), ..
            } = &view.state
            else {
                panic!()
            };
            pdf.canvas.as_ref().unwrap().proto.timings.borrow().clone()
        });
        let med = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            (v[v.len() / 2], v[v.len() * 9 / 10])
        };
        let (h, d, r, t) = (med(&mut handle), med(&mut draw), med(&mut render), med(&mut total));
        let mut painted = painted;
        let p = if painted.is_empty() {
            (f64::NAN, f64::NAN)
        } else {
            med(&mut painted)
        };
        let line = format!(
            "{finished:>4} finished strokes{}: event handled {:.2} ms, frame drawn {:.2} ms (p90 {:.2}), rendered+read back {:.2} ms; event to pixels median {:.2} ms, p90 {:.2} ms; event to ink painted (in the frame) {:.2} ms\n",
            if cache { " (one bitmap a page)" } else { " (all paths)" },
            h.0,
            d.0,
            d.1,
            r.0,
            t.0,
            t.1,
            p.0
        );
        eprint!("{line}");
        report.push_str(&line);
        shot.save(&format!("ink-{finished}{}", if cache { "-cached" } else { "" }));
    }
    report.push_str(
        "(unoptimized test build; the render step includes reading the texture back, which a window does not do)\n",
    );
    std::fs::write(out("ink-latency.txt"), report).unwrap();
}

/// What VoiceOver gets: the accessibility tree GPUI sends macOS (AccessKit), with notes as boxes with a role and a
/// label, and the page ink only painted.
#[test]
#[ignore]
fn proto_accessibility_tree() {
    let mut shot = open(
        1240.,
        860.,
        reading(76, 0.0, Zoom::Scale(0.58), ReadMode::Book, Theme::Light),
    );
    shot.cx
        .update_window(shot.window, |_, window, _| window.force_a11y_active())
        .unwrap();
    shot.frames(3);
    let json = shot
        .cx
        .update_window(shot.window, |_, window, _| window.debug_a11y_tree_json())
        .unwrap()
        .unwrap_or_default();
    std::fs::write(out("a11y-tree.json"), &json).unwrap();
    let notes = json.matches("Note on page").count();
    let lifted = json.matches("Lifted note").count();
    let desk = json.matches("Desk note").count();
    let roles_note = json.matches("\"Note\"").count();
    let report = format!(
        "a11y tree: {} bytes; labels 'Note on page': {notes} (cards and flags), 'Lifted note': {lifted}, 'Desk note': {desk}; role Note nodes: {roles_note}\n",
        json.len()
    );
    eprint!("{report}");
    std::fs::write(out("a11y.txt"), report).unwrap();
}
