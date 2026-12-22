//! Per-instance deferred reads and real FileView continuations, without a user store or editor process.
use super::{Body, Clip, FileView, FileViewState, State, VideoFile};
use crate::{Place, file_lifetime::Guard, palette::Palette, web::WebView};
use futures::channel::oneshot;
use gpui_kit::component::input::EditorState;
use gpui_kit::{AppContext, Context, IntoElement, Render, TestAppContext, Window, WindowAppearance, div};
use nexus_workbench::output_files::{self, Preview};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};

/// Own only this fixture's UUID directory; never touch application stores or settings.
struct TempDir(std::path::PathBuf);
impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("nexus files fixture {}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&path).expect("create isolated fixture directory");
        Self(path)
    }
    fn path(&self) -> &std::path::Path {
        &self.0
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Host;
impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
fn init(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        cx.set_global(crate::pages::Theme(Palette::for_choice(
            crate::palette::ThemeChoice::Light,
            WindowAppearance::Light,
        )))
    });
}
fn place(root: &std::path::Path) -> Place {
    Place::Here(Ok(crate::code::SessionFolder {
        path: root.into(),
        base: None,
    }))
}
fn preview(root: &std::path::Path, path: &str) -> Result<(Preview, bool), String> {
    output_files::read(root, path).map(|read| (read, true))
}

#[gpui_kit::test]
fn held_preview_checks_frozen_authority_before_constructing_a_body(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("note.md"), "# Original source").unwrap();
    let epoch = Arc::new(AtomicU64::new(1));
    let captured = epoch.clone();
    let guard: Guard = Arc::new(move || captured.load(Ordering::SeqCst) == 1);
    let (send, pending) = oneshot::channel();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = host.update_in(cx, |_, window, cx| {
        cx.new(|cx| {
            FileView::fixture_preview(
                place(dir.path()),
                FileViewState {
                    path: "note.md".into(),
                    ..Default::default()
                },
                guard,
                pending,
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| assert!(matches!(view.state, State::Opening)));
    epoch.store(3, Ordering::SeqCst); // Same visible account can return; this accepted proof cannot.
    assert!(send.send(preview(dir.path(), "note.md")).is_ok());
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(!view.is_current());
        assert!(matches!(view.state, State::Opening));
    });
    let fresh = host.update_in(cx, |_, window, cx| {
        cx.new(|cx| FileView::new(place(dir.path()), "note.md".into(), window, cx))
    });
    cx.run_until_parked();
    fresh.read_with(cx, |view, _| match &view.state {
        State::Ready {
            preview,
            body: Body::Markdown { .. },
        } => assert_eq!(preview.text.as_deref(), Some("# Original source")),
        _ => panic!("fresh authorized preview must construct its actual Markdown view"),
    });
}

#[gpui_kit::test]
fn retiring_a_strong_old_view_keeps_selection_but_releases_body_and_blocks_actions(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("source.rs"), "first\nsecond\nthird").unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let original = FileViewState {
        path: "source.rs".into(),
        line: Some(2),
        source: true,
        zoom: true,
        pdf_page: None,
    };
    let view = host.update_in(cx, |_, window, cx| {
        cx.new(|cx| FileView::restore(place(dir.path()), original.clone(), Arc::new(|| true), window, cx))
    });
    cx.run_until_parked();
    let saved = view.update(cx, |view, cx| {
        assert!(matches!(
            view.state,
            State::Ready {
                body: Body::Code { .. },
                ..
            }
        ));
        let saved = view.snapshot();
        view.retire(cx);
        saved
    });
    assert_eq!(saved, original);
    let records = Arc::new(Mutex::new(Vec::new()));
    let record = records.clone();
    let fixture = crate::editor_choice::Fixture {
        load: Arc::new(|| panic!("a retired view must not even discover editors")),
        launch: Arc::new(move |request, _| {
            record.lock().unwrap().push(request);
            Ok(())
        }),
    };
    view.update_in(cx, |view, window, cx| {
        view.fixture_editor(fixture);
        view.open_in_editor(cx);
        view.read(window, cx);
        view.copy_path(cx);
        view.open_in_app(cx);
        view.open_line(Some(9));
        assert!(view.is_retired());
        assert!(matches!(view.state, State::Failed(_)));
        assert!(view.notice.is_none());
        assert_eq!(view.snapshot().line, Some(2));
    });
    cx.run_until_parked();
    assert!(records.lock().unwrap().is_empty());
    let fresh = host.update_in(cx, |_, window, cx| {
        cx.new(|cx| FileView::restore(place(dir.path()), saved, Arc::new(|| true), window, cx))
    });
    cx.run_until_parked();
    assert_ne!(fresh.entity_id(), view.entity_id());
    fresh.read_with(cx, |view, _| {
        assert!(view.is_current());
        assert_eq!(view.snapshot(), original);
        assert!(matches!(view.state, State::Ready { .. }));
    });
}

#[gpui_kit::test]
fn editor_dispatch_freezes_folder_path_line_and_reads_current_per_instance_preference(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("nested file.rs"), "first\nsecond").unwrap();
    let choice = Arc::new(Mutex::new(Some("zed".to_string())));
    let records = Arc::new(Mutex::new(Vec::new()));
    let selected = choice.clone();
    let record = records.clone();
    let fixture = crate::editor_choice::Fixture {
        load: Arc::new(move || {
            (
                vec![
                    nexus_workbench::editors::Editor {
                        id: "zed",
                        name: "Zed",
                        kind: "editor",
                    },
                    nexus_workbench::editors::Editor {
                        id: "code",
                        name: "Code",
                        kind: "editor",
                    },
                ],
                selected.lock().unwrap().clone(),
                String::new(),
            )
        }),
        launch: Arc::new(move |request, valid| {
            assert!(valid());
            record.lock().unwrap().push(request);
            Ok(())
        }),
    };
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = host.update_in(cx, |_, window, cx| {
        cx.new(|cx| {
            FileView::restore(
                place(dir.path()),
                FileViewState {
                    path: "nested file.rs".into(),
                    line: Some(2),
                    source: true,
                    ..Default::default()
                },
                Arc::new(|| true),
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    view.update(cx, |view, cx| {
        view.fixture_editor(fixture);
        view.open_in_editor(cx);
    });
    cx.run_until_parked();
    *choice.lock().unwrap() = Some("code".into());
    view.update(cx, |view, cx| view.open_in_editor(cx));
    cx.run_until_parked();
    let records = records.lock().unwrap();
    assert_eq!(records.len(), 2);
    for record in records.iter() {
        assert_eq!(record.root, dir.path());
        assert_eq!(record.file, "nested file.rs");
        assert_eq!(record.line, Some(2));
    }
    assert_eq!(records[0].editor.as_deref(), Some("zed"));
    assert_eq!(records[1].editor.as_deref(), Some("code"));
}

#[gpui_kit::test]
fn editor_queued_before_retirement_cannot_discover_or_launch_afterward(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("source.rs"), "text").unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = host.update_in(cx, |_, window, cx| {
        cx.new(|cx| FileView::new(place(dir.path()), "source.rs".into(), window, cx))
    });
    cx.run_until_parked();
    view.update(cx, |view, cx| {
        assert!(matches!(view.state, State::Ready { .. }));
        view.fixture_editor(crate::editor_choice::Fixture {
            load: Arc::new(|| panic!("queued retired work must refuse before preference discovery")),
            launch: Arc::new(|_, _| panic!("queued retired work must not launch")),
        });
        view.open_in_editor(cx);
        view.retire(cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(view.is_retired());
        assert!(view.notice.is_none());
    });
}

#[gpui_kit::test]
fn held_video_result_cannot_create_a_player_after_authority_loss(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    let path = dir.path().join("clip.mp4");
    std::fs::write(&path, b"isolated fixture video").unwrap();
    let live = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let current = live.clone();
    let (send, pending) = oneshot::channel();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = host.update_in(cx, |_, window, cx| {
        cx.new(|cx| {
            let mut view = FileView::unread(
                place(dir.path()),
                FileViewState {
                    path: "clip.mp4".into(),
                    ..Default::default()
                },
                Arc::new(move || current.load(Ordering::SeqCst)),
            );
            view.pending_video = Some(pending);
            view.read(window, cx);
            view
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| assert!(matches!(view.state, State::Video(Clip::Loading))));
    live.store(false, Ordering::SeqCst);
    assert!(send.send(Ok(VideoFile { path, copy: false })).is_ok());
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(
            matches!(view.state, State::Video(Clip::Loading)),
            "revoked result must not create a native player"
        )
    });
    let (send, pending) = oneshot::channel();
    let fresh = host.update_in(cx, |_, window, cx| {
        cx.new(|cx| {
            let mut view = FileView::unread(
                place(dir.path()),
                FileViewState {
                    path: "clip.mp4".into(),
                    ..Default::default()
                },
                Arc::new(|| true),
            );
            view.pending_video = Some(pending);
            view.read(window, cx);
            view
        })
    });
    cx.run_until_parked();
    assert!(send.send(Err(Clip::Failed("expected decoder error".into()))).is_ok());
    cx.run_until_parked();
    fresh.read_with(cx, |view, _| {
        assert!(
            matches!(&view.state, State::Video(Clip::Failed(error)) if error.as_ref() == "expected decoder error"),
            "current video completion must still publish its result"
        )
    });
}

#[gpui_kit::test]
fn the_canvas_opens_the_pdf_lays_out_every_page_and_draws_the_ones_in_view(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("pages.pdf"), super::super::pdf::tests::pdf(3)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = host.update_in(cx, |_, window, cx| {
        cx.new(|cx| {
            FileView::restore(
                place(dir.path()),
                FileViewState {
                    path: "pages.pdf".into(),
                    ..Default::default()
                },
                Arc::new(|| true),
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    // The render thread is a real thread: give it turns until the pages it was asked for come back.
    let drawn = |view: &FileView| match &view.state {
        State::Ready {
            body: Body::Pdf(pdf), ..
        } => pdf
            .canvas
            .as_ref()
            .map(|canvas| canvas.shown.iter().filter(|(_, _, image)| image.is_some()).count()),
        _ => None,
    };
    for _ in 0..400 {
        view.update_in(cx, |view, window, cx| {
            view.width = 400.;
            view.draw_pdf(window, cx);
        });
        cx.run_until_parked();
        if view.read_with(cx, |view, _| drawn(view)) == Some(3) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    view.read_with(cx, |view, _| {
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &view.state
        else {
            panic!("a loaded PDF");
        };
        assert_eq!(pdf.pages, Some(3));
        assert_eq!(pdf.page, 1);
        let canvas = pdf.canvas.as_ref().expect("the canvas opened");
        assert_eq!(canvas.layout.as_ref().map(|layout| layout.pages.len()), Some(3));
        assert_eq!(drawn(view), Some(3), "the three pages fit in an 800 px view and draw");
    });
    // Once drawn, more paints at the same zoom draw nothing again (each drawing repaints, so a re-ask would loop).
    let rendered = |view: &FileView| match &view.state {
        State::Ready {
            body: Body::Pdf(pdf), ..
        } => pdf.canvas.as_ref().map_or(0, |canvas| canvas.rendered),
        _ => 0,
    };
    let settled = view.read_with(cx, |view, _| rendered(view));
    for _ in 0..10 {
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
    }
    assert_eq!(view.read_with(cx, |view, _| rendered(view)), settled);
}

#[gpui_kit::test]
fn the_pdf_page_field_follows_printed_labels_but_saves_file_positions(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    let catalog = "/PageLabels << /Nums [0 << /S /r >> 2 << /S /r >> 14 << /S /D >>] >>";
    let bytes = super::super::pdf::tests::pdf_built(72, "", catalog, "");
    std::fs::write(dir.path().join("pages.pdf"), bytes).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = host.update_in(cx, |_, window, cx| {
        cx.new(|cx| {
            FileView::restore(
                place(dir.path()),
                FileViewState {
                    path: "pages.pdf".into(),
                    ..Default::default()
                },
                Arc::new(|| true),
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        view.width = 640.;
        view.draw_pdf(window, cx);
    });
    cx.run_until_parked();
    for (mode, input, file_page, shown) in [
        (super::ReadMode::Continuous, "56", 70, "Page 56 (70 of 72)"),
        (super::ReadMode::Book, "57", 71, "Page 57 (71 of 72)"),
        (super::ReadMode::OnePage, "iv", 6, "Page iv (6 of 72)"),
        (super::ReadMode::Continuous, "#56", 56, "Page 42 (56 of 72)"),
    ] {
        view.update_in(cx, |view, window, cx| {
            view.set_mode(mode, cx);
            view.start_goto(window, cx);
            let State::Ready {
                body: Body::Pdf(pdf), ..
            } = &view.state
            else {
                panic!("expected a PDF")
            };
            pdf.goto.as_ref().unwrap().0.update(cx, |field, cx| {
                field.set_value(input, window, cx);
                cx.emit(super::InputEvent::PressEnter {
                    secondary: false,
                    shift: false,
                });
            });
        });
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            let State::Ready {
                body: Body::Pdf(pdf), ..
            } = &view.state
            else {
                panic!("expected a PDF")
            };
            assert!(pdf.goto.is_none());
            assert_eq!(pdf.indicator(), shown);
            assert_eq!(view.snapshot().pdf_page, Some(file_page));
        });
    }
}

#[gpui_kit::test]
fn back_after_following_a_link_returns_to_the_same_line_at_another_zoom_and_a_new_jump_forgets_forward(
    cx: &mut TestAppContext,
) {
    init(cx);
    let dir = TempDir::new();
    // Forty pages, the first four numbered i to iv; on page i a link to page 30 (object 61), as a figure reference.
    let catalog = "/PageLabels << /Nums [0 << /S /r >> 4 << /S /D >>] >>";
    let link = "/Annots [<< /Type /Annot /Subtype /Link /Rect [72 600 300 620] /Dest [61 0 R /XYZ 0 792 null] >>]";
    let bytes = super::super::pdf::tests::pdf_built(40, "", catalog, link);
    std::fs::write(dir.path().join("book.pdf"), bytes).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = host.update_in(cx, |_, window, cx| {
        cx.new(|cx| {
            FileView::restore(
                place(dir.path()),
                FileViewState {
                    path: "book.pdf".into(),
                    ..Default::default()
                },
                Arc::new(|| true),
                window,
                cx,
            )
        })
    });
    fn with_pdf(view: &mut FileView) -> &mut super::PdfPages {
        match &mut view.state {
            State::Ready {
                body: Body::Pdf(pdf), ..
            } => pdf,
            _ => panic!("expected a PDF"),
        }
    }
    fn state(view: &mut FileView) -> (usize, Option<String>) {
        let pdf = with_pdf(view);
        (pdf.page, pdf.back_label())
    }
    let draw = |cx: &mut gpui_kit::VisualTestContext| {
        view.update_in(cx, |view, window, cx| {
            view.width = 640.;
            view.draw_pdf(window, cx);
        });
        cx.run_until_parked();
    };
    // The render thread is a real thread: give it turns until page i's text, with its link, comes back.
    let mut target = None;
    for _ in 0..400 {
        draw(cx);
        target = view.update(cx, |view, _| {
            let canvas = with_pdf(view).canvas.as_ref()?;
            Some(canvas.texts.get(&0)?.links.first()?.target.clone())
        });
        if target.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let target = target.expect("page i's link");
    // Reading a little way down page i, the link is followed.
    let before = view.update(cx, |view, cx| {
        let pdf = with_pdf(view);
        let canvas = pdf.canvas.as_mut().expect("the canvas opened");
        canvas.scroll_to((0., 150.));
        let before = canvas.spot(640.).expect("laid out");
        assert_eq!(pdf.back_label(), None, "no jump yet");
        view.follow(target, cx);
        before
    });
    assert_eq!(before.page, 1);
    assert!(before.down > 0.1, "{before:?}");
    draw(cx);
    let back_to_i = Some("Back to page i".to_string());
    assert_eq!(view.update(cx, |view, _| state(view)), (30, back_to_i.clone()));
    // Scrolling, turning a page and zooming are not jumps.
    view.update(cx, |view, cx| {
        let canvas = with_pdf(view).canvas.as_mut().unwrap();
        let top = canvas.layout.as_ref().unwrap().pages[29][1];
        canvas.scroll_to((0., top + 100.));
        cx.notify();
    });
    draw(cx);
    view.update(cx, |view, cx| view.turn(1, cx));
    draw(cx);
    view.update(cx, |view, cx| view.zoom_canvas(Some(2.), None, cx));
    draw(cx);
    let turned = view.update(cx, |view, _| state(view));
    assert_eq!(turned.1, back_to_i, "still one way back: {turned:?}");
    // Back lands on the same line of page i at twice the zoom, and the chip leaves.
    view.update(cx, |view, cx| assert!(view.travel(true, cx)));
    draw(cx);
    view.update(cx, |view, _| {
        let pdf = with_pdf(view);
        let after = pdf.canvas.as_ref().unwrap().spot(640.).unwrap();
        assert_eq!(after.page, 1);
        assert!((after.down - before.down).abs() < 1e-3, "{after:?} and {before:?}");
        assert_eq!((pdf.page, pdf.back_label()), (1, None));
    });
    // Forward returns to where Back was pressed, and offers the way back again.
    view.update(cx, |view, cx| assert!(view.travel(false, cx)));
    draw(cx);
    let forward = view.update(cx, |view, _| state(view));
    assert_eq!(forward.1, back_to_i);
    assert_eq!(forward.0, turned.0);
    // A new jump after going back forgets the way forward.
    view.update(cx, |view, cx| {
        assert!(view.travel(true, cx));
        view.go_to(10, cx);
        assert!(!view.travel(false, cx), "nothing forward after a new jump");
        assert_eq!(state(view).1, Some("Back to page i".to_string()));
    });
    // One page at a time keeps the same history, by page.
    view.update(cx, |view, cx| {
        view.set_mode(super::ReadMode::OnePage, cx);
        view.go_to(5, cx);
        assert_eq!(state(view), (5, Some("Back to page 6".to_string())));
        assert!(view.travel(true, cx));
        assert_eq!(state(view).0, 10);
    });
}

/// The PDF one page at a time, the path these draws go through (the PDF reader's canvas has its own thread).
fn one_page(view: &mut FileView) {
    if let State::Ready {
        body: Body::Pdf(pdf), ..
    } = &mut view.state
    {
        pdf.mode = super::ReadMode::OnePage;
    }
}

#[gpui_kit::test]
fn held_pdf_draw_cannot_publish_after_revocation_and_a_fresh_draw_still_works(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    let bytes = super::super::pdf::tests::pdf(3);
    std::fs::write(dir.path().join("pages.pdf"), &bytes).unwrap();
    let live = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let current = live.clone();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = host.update_in(cx, |_, window, cx| {
        cx.new(|cx| {
            FileView::restore(
                place(dir.path()),
                FileViewState {
                    path: "pages.pdf".into(),
                    pdf_page: Some(2),
                    ..Default::default()
                },
                Arc::new(move || current.load(Ordering::SeqCst)),
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    let (send, pending) = oneshot::channel();
    view.update_in(cx, |view, window, cx| {
        view.width = 330.;
        view.pending_pdf = Some(pending);
        one_page(view);
        view.draw_pdf(window, cx);
    });
    cx.run_until_parked();
    live.store(false, Ordering::SeqCst);
    assert!(
        send.send(super::super::pdf::draw(Arc::new(bytes.clone()), 1, 306., 1.))
            .is_ok()
    );
    cx.run_until_parked();
    view.read_with(cx, |view, _| match &view.state {
        State::Ready {
            body: Body::Pdf(pdf), ..
        } => {
            assert!(pdf.drawn.is_none());
            assert!(pdf.pages.is_none());
        }
        _ => panic!("original loaded PDF"),
    });
    let fresh = host.update_in(cx, |_, window, cx| {
        cx.new(|cx| {
            FileView::restore(
                place(dir.path()),
                FileViewState {
                    path: "pages.pdf".into(),
                    pdf_page: Some(99),
                    ..Default::default()
                },
                Arc::new(|| true),
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    fresh.update_in(cx, |view, window, cx| {
        view.width = 330.;
        one_page(view);
        view.draw_pdf(window, cx);
    });
    cx.run_until_parked();
    fresh.read_with(cx, |view, _| match &view.state {
        State::Ready {
            body: Body::Pdf(pdf), ..
        } => {
            assert_eq!(pdf.page, 3, "restored page clamps to actual document");
            assert!(pdf.drawn.is_none());
        }
        _ => panic!("fresh loaded PDF"),
    });
    fresh.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
    cx.run_until_parked();
    fresh.read_with(cx, |view, _| match &view.state {
        State::Ready {
            body: Body::Pdf(pdf), ..
        } => {
            assert!(pdf.drawn.is_some());
            assert_eq!(pdf.page, 3);
            assert_eq!(pdf.pages, Some(3));
        }
        _ => panic!("fresh drawn PDF"),
    });
}

#[gpui_kit::test]
fn retiring_an_html_preview_releases_its_actual_cef_owner_even_with_old_child_handles(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("document.html"), "<p>Original source</p>").unwrap();
    let (saved, probe) = crate::web::fixture_page(78559);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, old_page) = host.update_in(cx, |_, window, cx| {
        let page = cx.new(|cx| WebView::restore(saved, window, cx));
        let old_page = page.clone();
        let view = cx.new(|cx| {
            let mut view = FileView::unread(
                place(dir.path()),
                FileViewState {
                    path: "document.html".into(),
                    ..Default::default()
                },
                Arc::new(|| true),
            );
            let source = cx.new(|cx| EditorState::new(window, cx));
            view.state = State::Ready {
                preview: output_files::read(dir.path(), "document.html").unwrap(),
                body: Body::Html { page, source },
            };
            view
        });
        (view, old_page)
    });
    assert!(probe.alive());
    view.update(cx, |view, cx| view.retire(cx));
    cx.run_until_parked();
    assert!(
        !probe.alive(),
        "retired native document ownership must not survive an old entity handle"
    );
    assert!(!old_page.read_with(cx, |page, _| page.can_transfer()));
    view.read_with(cx, |view, _| {
        assert!(view.is_retired() && matches!(view.state, State::Failed(_)))
    });
}
