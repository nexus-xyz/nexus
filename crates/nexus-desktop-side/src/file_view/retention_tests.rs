//! Per-instance deferred reads and real FileView continuations, without a user store or editor process.
use super::{Body, Clip, FileView, FileViewState, State, VideoFile};
use crate::{Place, file_lifetime::Guard, palette::Palette, pdf_theme::Theme, web::WebView};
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
    }
    .into()))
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
        pdf: None,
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

/// Draw until every page the canvas shows has its drawing.
fn all_shown_drawn(view: &gpui_kit::Entity<FileView>, cx: &mut gpui_kit::VisualTestContext) {
    for _ in 0..400 {
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
        let done = view.update(cx, |view, _| {
            let canvas = pdf_of(view).canvas.as_ref().unwrap();
            !canvas.shown.is_empty() && canvas.shown.iter().all(|(_, _, image)| image.is_some())
        });
        if done {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the pages in view never drew");
}

#[gpui_kit::test]
fn a_page_theme_draws_the_pages_in_view_again_in_it_lets_the_others_go_and_comes_back_with_the_file(
    cx: &mut TestAppContext,
) {
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("pages.pdf"), super::super::pdf::tests::pdf(3)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let saved = FileViewState {
        path: "pages.pdf".into(),
        ..Default::default()
    };
    let view = open_laid_out(&host, dir.path(), saved, cx);
    all_shown_drawn(&view, cx);
    let (pages, rendered) = view.update(cx, |view, cx| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        let keys = canvas.drawn_keys();
        assert!(keys.iter().all(|key| key.theme == Theme::Light), "{keys:?}");
        let mut pages: Vec<usize> = keys.iter().map(|key| key.page).collect();
        pages.sort();
        let rendered = canvas.rendered;
        view.set_page_theme(Theme::Dark, cx);
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        assert!(canvas.drawn_keys().is_empty(), "the Light drawings are let go");
        assert!(canvas.shown.is_empty());
        (pages, rendered)
    });
    all_shown_drawn(&view, cx);
    let state = view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        let keys = canvas.drawn_keys();
        assert!(keys.iter().all(|key| key.theme == Theme::Dark), "{keys:?}");
        let mut again: Vec<usize> = keys.iter().map(|key| key.page).collect();
        again.sort();
        assert_eq!(again, pages, "the same pages, drawn again");
        assert_eq!(canvas.rendered, rendered + pages.len());
        let state = view.snapshot();
        assert_eq!(state.pdf.unwrap().theme, Theme::Dark);
        state
    });
    // The same theme again draws nothing more.
    view.update(cx, |view, cx| view.set_page_theme(Theme::Dark, cx));
    all_shown_drawn(&view, cx);
    assert_eq!(
        view.update(cx, |view, _| pdf_of(view).canvas.as_ref().unwrap().rendered),
        rendered + pages.len()
    );
    // Opened again from its state, the file is on Dark pages; one page at a time draws them so too.
    let again = open_laid_out(&host, dir.path(), state, cx);
    again.update(cx, |view, cx| {
        assert_eq!(pdf_of(view).theme, Theme::Dark);
        view.set_mode(super::ReadMode::OnePage, cx);
        view.set_page_theme(Theme::Sepia, cx);
    });
    let mut drawn = None;
    for _ in 0..400 {
        again.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
        drawn = again.update(cx, |view, _| pdf_of(view).drawn.clone());
        if drawn.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let (sheets, _) = drawn.expect("the page drew one page at a time");
    assert_eq!(
        again.update(cx, |view, _| pdf_of(view).asked.map(|asked| asked.4)),
        Some(Theme::Sepia)
    );
    let paper = Theme::Sepia.paper();
    let expected = [(paper >> 16) as u8, (paper >> 8) as u8, paper as u8];
    let margin = super::super::pdf::tests::rgba_at(&sheets[0].image, 4, 4);
    assert!(
        margin[..3].iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
        "{margin:?}"
    );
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
    view.update(cx, |view, cx| {
        view.zoom_canvas(super::super::pdf_layout::Zoom::Scale(2.), None, cx)
    });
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

/// Three pages of one passage: the first ends on a word hyphenated over the break, the last starts a new sentence.
fn passage_pdf() -> Vec<u8> {
    super::super::pdf::tests::pdf_pages(&[
        "BT /F1 12 Tf 72 720 Td (Chapter 1) Tj ET \
         BT /F1 12 Tf 72 96 Td (Shallow networks can approximate) Tj 0 -16 Td (any function, but deep ones gener-) Tj ET",
        "BT /F1 12 Tf 72 720 Td (alize better with fewer) Tj 0 -16 Td (parameters.) Tj ET",
        "BT /F1 12 Tf 72 720 Td (Every layer folds the input space.) Tj ET",
    ])
}

#[gpui_kit::test]
fn copying_a_selection_over_pages_not_read_yet_waits_for_their_text_and_joins_the_hyphenated_word(
    cx: &mut TestAppContext,
) {
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("passage.pdf"), passage_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let saved = FileViewState {
        path: "passage.pdf".into(),
        ..Default::default()
    };
    let view = open_laid_out(&host, dir.path(), saved, cx);
    // Only the first page shows in the view, so only its text is read.
    first_page_read(&view, cx);
    view.update_in(cx, |view, window, cx| {
        let canvas = pdf_of(view).canvas.as_mut().unwrap();
        assert!(!canvas.texts.contains_key(&1) && !canvas.texts.contains_key(&2));
        // From the "S" of "Shallow" to the end of the third page.
        let first = canvas.texts[&0]
            .glyphs
            .iter()
            .position(|glyph| glyph.text == "S")
            .unwrap();
        let mark = |page, glyph| super::super::reader::Mark { page, glyph };
        canvas.selection = Some((mark(0, first), mark(2, usize::MAX)));
        view.copy_selection(&super::CopyPdfText, window, cx);
        assert!(
            cx.read_from_clipboard().is_none(),
            "nothing copied before every page has its text"
        );
    });
    cx.run_until_parked();
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(
        copied.as_deref(),
        Some(
            "Shallow networks can approximate any function, but deep ones generalize better with fewer parameters. \
             Every layer folds the input space."
        )
    );
}

/// Five pages of a book, printed pages 60 to 64, with an author and a title. Each page has a running header and
/// footer, the left pages' unlike the right pages'; the third page's last line, near its foot, breaks a word that the
/// fourth goes on with.
fn book_pdf() -> Vec<u8> {
    let bodies = [
        "(Page text.) Tj",
        "(Page text.) Tj",
        "(Shallow networks can approximate) Tj 0 -500 Td (any function, but deep ones gener-) Tj",
        "(alize better with fewer) Tj 0 -16 Td (parameters.) Tj",
        "(Page text.) Tj",
    ];
    let streams: Vec<String> = bodies
        .iter()
        .enumerate()
        .map(|(n, body)| {
            let number = 60 + n;
            let (header, footer) = if n % 2 == 0 {
                (format!("{number} 5 Loss functions"), "This work is subject to a license.")
            } else {
                (format!("5.3 Example 1: univariate regression {number}"), "Draft: please send errata.")
            };
            format!(
                "BT /F1 9 Tf 72 680 Td ({header}) Tj ET BT /F1 12 Tf 72 600 Td {body} ET BT /F1 9 Tf 72 70 Td ({footer}) Tj ET"
            )
        })
        .collect();
    super::super::pdf::tests::pdf_described(
        &streams.iter().map(String::as_str).collect::<Vec<_>>(),
        "/PageLabels << /Nums [0 << /S /D /St 60 >>] >>",
        "/Info << /Title (Understanding Deep Learning: A Primer) /Author (Simon J. D. Prince) >>",
    )
}

#[gpui_kit::test]
fn copying_with_citation_over_a_page_break_leaves_out_the_running_heads_and_cites_the_printed_pages(
    cx: &mut TestAppContext,
) {
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("book.pdf"), book_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let saved = FileViewState {
        path: "book.pdf".into(),
        ..Default::default()
    };
    let view = open_laid_out(&host, dir.path(), saved, cx);
    first_page_read(&view, cx);
    let mark = |page, glyph| super::super::reader::Mark { page, glyph };
    // From the "S" of "Shallow", after the 19 glyphs of "62 5 Loss functions" (its spaces are glyphs too), to the end
    // of the fourth page.
    let selection = (mark(2, 19), mark(3, usize::MAX));
    view.update_in(cx, |view, window, cx| {
        // A right click with nothing selected opens no menu.
        view.open_pdf_menu(gpui_kit::point(gpui_kit::px(100.), gpui_kit::px(100.)), window, cx);
        assert!(pdf_of(view).menu.is_none());
        pdf_of(view).canvas.as_mut().unwrap().selection = Some(selection);
        view.copy_with_citation(&super::CopyPdfCitation, window, cx);
    });
    cx.run_until_parked();
    let cited = "Shallow networks can approximate any function, but deep ones generalize better with fewer parameters.\n\
                 — Simon J. D. Prince, Understanding Deep Learning, pp. 62–63";
    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()).as_deref(),
        Some(cited)
    );
    view.update(cx, |view, _| {
        let texts = &pdf_of(view).canvas.as_ref().unwrap().texts;
        assert_eq!(texts[&2].glyphs[19].text, "S");
        assert!(
            (0..5).all(|page| texts.contains_key(&page)),
            "the pages around were read too"
        );
    });
    // ⌘C copies the passage alone; the right-click menu over the selection copies it with its citation, and closes.
    view.update_in(cx, |view, window, cx| {
        view.copy_selection(&super::CopyPdfText, window, cx);
        let plain = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(plain.as_deref(), cited.split('\n').next());
        view.open_pdf_menu(gpui_kit::point(gpui_kit::px(100.), gpui_kit::px(100.)), window, cx);
        assert!(
            pdf_of(view).menu.is_some(),
            "a right click over a selection opens the menu"
        );
        view.copy_pdf(true, cx);
        assert!(pdf_of(view).menu.is_none(), "the menu closes once it copies");
    });
    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()).as_deref(),
        Some(cited)
    );
}

#[gpui_kit::test]
fn a_drag_held_below_the_view_scrolls_it_and_carries_the_selection_onto_the_next_pages(cx: &mut TestAppContext) {
    use gpui_kit::{Bounds, point, px, size};
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("passage.pdf"), passage_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let saved = FileViewState {
        path: "passage.pdf".into(),
        ..Default::default()
    };
    let view = open_laid_out(&host, dir.path(), saved, cx);
    first_page_read(&view, cx);
    // The view as painted at the window's top left, 640 by 800; the press on the "S" of "Shallow", near its bottom.
    let press = view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_mut().unwrap();
        canvas
            .view
            .set(Some(Bounds::new(point(px(0.), px(0.)), size(px(640.), px(800.)))));
        let [left, top, _, bottom] = canvas.texts[&0]
            .glyphs
            .iter()
            .find(|glyph| glyph.text == "S")
            .unwrap()
            .rect;
        let (x, y) = canvas.layout.as_ref().unwrap().place(0, left + 1., (top + bottom) / 2.);
        let (scroll_x, scroll_y) = canvas.scrolled();
        point(px(x - scroll_x), px(y - scroll_y))
    });
    // Pressed there, then held just below the view: the view scrolls on its own, each frame painting.
    view.update_in(cx, |view, window, cx| {
        view.select_on_canvas(press, true, false, window, cx);
        view.select_on_canvas(point(px(320.), px(820.)), false, false, window, cx);
    });
    for _ in 0..60 {
        cx.executor().advance_clock(std::time::Duration::from_millis(34));
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
    }
    view.update_in(cx, |view, window, cx| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        assert!(canvas.scrolled().1 > 800., "scrolled {:?}", canvas.scrolled());
        let (from, to) = canvas.selection.unwrap();
        assert_eq!(from.page, 0);
        assert_eq!(to.page, 2, "held below the view, the selection reaches the third page");
        view.select_on_canvas(point(px(320.), px(820.)), false, true, window, cx);
    });
    let text = view.update(cx, |view, _| pdf_of(view).selected_text()).unwrap();
    assert!(
        text.starts_with("Shallow networks") && text.contains("generalize better with fewer parameters."),
        "{text}"
    );
}

/// Forty pages; on the first a reference to page 30 that lands 400 points up it, and a web link under it.
fn linked_pdf() -> Vec<u8> {
    let links = "/Annots [\
         << /Type /Annot /Subtype /Link /Rect [72 600 300 620] /Dest [61 0 R /XYZ 0 400 null] >> \
         << /Type /Annot /Subtype /Link /Rect [72 500 300 520] /A << /S /URI /URI (https://udlbook.github.io) >> >> ]";
    super::super::pdf::tests::pdf_built(40, "", "", links)
}

#[gpui_kit::test]
fn resting_on_a_link_previews_the_band_of_the_page_it_lands_on_and_a_click_still_jumps_and_records_history(
    cx: &mut TestAppContext,
) {
    use super::pdf_canvas::{PREVIEW_DELAY, PREVIEW_GRACE};
    use gpui_kit::{Bounds, point, px, size};
    use std::time::Duration;
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("book.pdf"), linked_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let saved = FileViewState {
        path: "book.pdf".into(),
        ..Default::default()
    };
    let view = open_laid_out(&host, dir.path(), saved, cx);
    first_page_read(&view, cx);
    let draw = |cx: &mut gpui_kit::VisualTestContext| {
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
    };
    let drawn_30 = |view: &mut FileView| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        canvas.drawings_of(29)
    };
    // Resting on the reference: nothing until the delay has passed, then the preview of page 30.
    view.update(cx, |view, cx| view.hover_link(0, 0, true, cx));
    cx.executor().advance_clock(PREVIEW_DELAY - Duration::from_millis(50));
    draw(cx);
    view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        assert_eq!(canvas.preview_page(), None, "not before the delay");
        assert_eq!(drawn_30(view), 0, "and page 30 is not asked for");
    });
    cx.executor().advance_clock(Duration::from_millis(100));
    for _ in 0..3 {
        draw(cx);
    }
    view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        assert_eq!(canvas.preview_page(), Some(29));
        assert_eq!(canvas.previewed().map(|(_, link)| link.lands), Some(Some(392.)));
        assert!(canvas.preview.is_some(), "page 30 drawn for the popover");
        assert_eq!(drawn_30(view), 1);
    });
    // Leaving the link for the popover keeps it; leaving both closes it after the grace.
    view.update(cx, |view, cx| {
        view.hover_link(0, 0, false, cx);
        view.hover_preview(true, cx);
    });
    cx.executor().advance_clock(PREVIEW_GRACE * 2);
    draw(cx);
    assert_eq!(
        view.update(cx, |view, _| pdf_of(view).canvas.as_ref().unwrap().preview_page()),
        Some(29)
    );
    view.update(cx, |view, cx| view.hover_preview(false, cx));
    cx.executor().advance_clock(PREVIEW_GRACE + Duration::from_millis(10));
    draw(cx);
    assert_eq!(
        view.update(cx, |view, _| pdf_of(view).canvas.as_ref().unwrap().preview_page()),
        None
    );
    // Shown again, a click on the link closes it, jumps to page 30 and offers the way back, as before.
    view.update(cx, |view, cx| view.hover_link(0, 0, true, cx));
    cx.executor().advance_clock(PREVIEW_DELAY);
    draw(cx);
    let press = view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_mut().unwrap();
        assert_eq!(canvas.preview_page(), Some(29));
        canvas
            .view
            .set(Some(Bounds::new(point(px(0.), px(0.)), size(px(640.), px(800.)))));
        let (x, y) = canvas.layout.as_ref().unwrap().place(0, 186., 182.);
        let (scroll_x, scroll_y) = canvas.scrolled();
        point(px(x - scroll_x), px(y - scroll_y))
    });
    view.update_in(cx, |view, window, cx| {
        view.select_on_canvas(press, true, false, window, cx);
        assert_eq!(
            pdf_of(view).canvas.as_ref().unwrap().preview_page(),
            None,
            "a press closes it"
        );
        view.select_on_canvas(press, false, true, window, cx);
    });
    draw(cx);
    view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        assert_eq!((pdf.page, pdf.back_label()), (30, Some("Back to page 1".to_string())));
    });
}

#[gpui_kit::test]
fn leaving_a_link_before_its_preview_shows_asks_for_nothing_and_a_web_link_previews_its_address(
    cx: &mut TestAppContext,
) {
    use super::super::pdf::LinkTarget;
    use super::pdf_canvas::PREVIEW_DELAY;
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("book.pdf"), linked_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let saved = FileViewState {
        path: "book.pdf".into(),
        ..Default::default()
    };
    let view = open_laid_out(&host, dir.path(), saved, cx);
    first_page_read(&view, cx);
    let draw = |cx: &mut gpui_kit::VisualTestContext| {
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
    };
    // Passing over the reference: its timer comes due after the pointer left, and shows and asks for nothing.
    view.update(cx, |view, cx| view.hover_link(0, 0, true, cx));
    cx.executor().advance_clock(PREVIEW_DELAY / 2);
    view.update(cx, |view, cx| view.hover_link(0, 0, false, cx));
    cx.executor().advance_clock(PREVIEW_DELAY * 2);
    draw(cx);
    view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        assert!(canvas.previewed().is_none());
        assert_eq!(canvas.drawings_of(29), 0, "page 30 never asked for");
    });
    // From the reference straight onto the web link: only the web link's preview shows, with its address.
    view.update(cx, |view, cx| view.hover_link(0, 0, true, cx));
    cx.executor().advance_clock(PREVIEW_DELAY / 2);
    view.update(cx, |view, cx| {
        view.hover_link(0, 0, false, cx);
        view.hover_link(0, 1, true, cx);
    });
    cx.executor().advance_clock(PREVIEW_DELAY);
    draw(cx);
    view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        let target = canvas.previewed().map(|(_, link)| link.target.clone());
        assert_eq!(target, Some(LinkTarget::Web("https://udlbook.github.io".into())));
        assert_eq!(canvas.preview_page(), None, "no page drawn for a web link");
        assert_eq!(canvas.drawings_of(29), 0);
    });
    // Escape closes it, and a scroll or a zoom closes one too.
    view.update(cx, |view, cx| assert!(view.close_preview(cx)));
    view.update(cx, |view, cx| view.hover_link(0, 1, true, cx));
    cx.executor().advance_clock(PREVIEW_DELAY);
    view.update(cx, |view, cx| {
        view.zoom_canvas(super::super::pdf_layout::Zoom::Scale(2.), None, cx);
        assert!(pdf_of(view).canvas.as_ref().unwrap().previewed().is_none());
    });
}

/// Draw until the first page's text has come.
fn first_page_read(view: &gpui_kit::Entity<FileView>, cx: &mut gpui_kit::VisualTestContext) {
    for _ in 0..400 {
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
        if view.update(cx, |view, _| {
            pdf_of(view).canvas.as_ref().unwrap().texts.contains_key(&0)
        }) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the first page's text never came");
}

fn pdf_of(view: &mut FileView) -> &mut super::PdfPages {
    match &mut view.state {
        State::Ready {
            body: Body::Pdf(pdf), ..
        } => pdf,
        _ => panic!("expected a PDF"),
    }
}

/// Open `path` in `dir` from `saved`, and draw it in a 640 px pane until its canvas has laid the pages out.
fn open_laid_out(
    host: &gpui_kit::Entity<Host>,
    dir: &std::path::Path,
    saved: FileViewState,
    cx: &mut gpui_kit::VisualTestContext,
) -> gpui_kit::Entity<FileView> {
    let place = place(dir);
    let view = host.update_in(cx, |_, window, cx| {
        cx.new(|cx| FileView::restore(place, saved, Arc::new(|| true), window, cx))
    });
    for _ in 0..400 {
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            view.width = 640.;
            view.draw_pdf(window, cx);
        });
        cx.run_until_parked();
        let laid_out = view.update(cx, |view, _| {
            let State::Ready {
                body: Body::Pdf(pdf), ..
            } = &view.state
            else {
                return false;
            };
            pdf.mode == super::ReadMode::OnePage || pdf.canvas.as_ref().is_some_and(|canvas| canvas.layout.is_some())
        });
        if laid_out {
            return view;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the PDF never laid out");
}

/// The page (from 1) at the canvas's reading line, `GAP` below the toolbar, and how far down it, in points: what the
/// reader sees there.
fn line_read(view: &mut FileView) -> (usize, f32) {
    let canvas = pdf_of(view).canvas.as_ref().expect("the canvas opened");
    let layout = canvas.layout.as_ref().expect("laid out");
    let (_, y) = canvas.scrolled();
    let spot = canvas.spot(640.).expect("laid out");
    // Across on the spot's page: in a spread, the side read.
    let left = layout.pages[spot.page - 1][0] + 1.;
    let line = y + super::pdf_toolbar::TOOLBAR + super::super::pdf_layout::GAP;
    let (page, _, down) = layout.locate(left, line);
    (page + 1, down)
}

#[gpui_kit::test]
fn a_pdf_opens_at_its_saved_spot_zoom_and_layout_and_a_shortened_one_at_its_last_page(cx: &mut TestAppContext) {
    use super::super::pdf_layout::{Spot, Zoom};
    use super::super::pdf_reading::Reading;
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("book.pdf"), super::super::pdf::tests::pdf(40)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let saved = Reading {
        spot: Spot { page: 30, down: 0.4 },
        zoom: Zoom::Scale(1.5),
        mode: super::ReadMode::Book,
        ..Reading::default()
    };
    let state = FileViewState {
        path: "book.pdf".into(),
        pdf_page: Some(30),
        pdf: Some(saved),
        ..Default::default()
    };
    let view = open_laid_out(&host, dir.path(), state.clone(), cx);
    view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        assert_eq!(
            (pdf.mode, pdf.zoom, pdf.page),
            (super::ReadMode::Book, Zoom::Scale(1.5), 30)
        );
        let canvas = pdf.canvas.as_ref().unwrap();
        let layout = canvas.layout.as_ref().unwrap();
        assert_eq!(layout.scale, 1.5);
        // Page 30 sits left of the spine in a spread wider than the pane: the view is across on it.
        assert!(canvas.scrolled().0 <= layout.pages[29][0], "{:?}", canvas.scrolled());
        let (page, down) = line_read(view);
        assert_eq!(page, 30);
        assert!((down - 0.4 * 792.).abs() * 1.5 < 1., "{down} points down page 30");
        let again = view.snapshot();
        assert_eq!(again.pdf_page, Some(30));
        let reading = again.pdf.unwrap();
        assert_eq!((reading.zoom, reading.mode), (saved.zoom, saved.mode));
        assert!((reading.spot.down - 0.4).abs() < 1e-3, "{reading:?}");
    });
    // The same state for a PDF that has since lost pages opens at its last page.
    std::fs::write(dir.path().join("book.pdf"), super::super::pdf::tests::pdf(12)).unwrap();
    let short = open_laid_out(&host, dir.path(), state, cx);
    short.update(cx, |view, _| {
        assert_eq!(pdf_of(view).page, 12);
        assert_eq!(view.snapshot().pdf.unwrap().spot, Spot::top(12));
    });
    // A state saved with only its page opens at that page's top, as before.
    let old = FileViewState {
        path: "book.pdf".into(),
        pdf_page: Some(5),
        ..Default::default()
    };
    let view = open_laid_out(&host, dir.path(), old, cx);
    view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        assert_eq!(
            (pdf.mode, pdf.zoom, pdf.page),
            (super::ReadMode::Continuous, Zoom::FitWidth, 5)
        );
        assert_eq!(view.snapshot().pdf.unwrap().spot, Spot::top(5));
    });
}

#[gpui_kit::test]
fn two_pdfs_closed_and_opened_again_each_open_where_they_were_left(cx: &mut TestAppContext) {
    use super::super::pdf_layout::Zoom;
    init(cx);
    let dir = TempDir::new();
    for name in ["first.pdf", "second.pdf"] {
        std::fs::write(dir.path().join(name), super::super::pdf::tests::pdf(40)).unwrap();
    }
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let only_path = |path: &str| FileViewState {
        path: path.into(),
        ..Default::default()
    };
    // The first is read in a book at 150%, a third of the way down page 20; the second one page at a time, on page 8.
    let first = open_laid_out(&host, dir.path(), only_path("first.pdf"), cx);
    first.update(cx, |view, cx| {
        view.zoom_canvas(Zoom::Scale(1.5), None, cx);
        view.set_mode(super::ReadMode::Book, cx);
        pdf_of(view).show(super::super::pdf_layout::Spot {
            page: 20,
            down: 1. / 3.,
        });
    });
    first.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
    let second = open_laid_out(&host, dir.path(), only_path("second.pdf"), cx);
    second.update(cx, |view, cx| {
        view.set_mode(super::ReadMode::OnePage, cx);
        view.go_to(8, cx);
    });
    second.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
    cx.run_until_parked();
    let left = [&first, &second].map(|view| view.update(cx, |view, _| view.snapshot().pdf.unwrap()));
    for view in [&first, &second] {
        view.update(cx, |view, cx| view.retire(cx));
    }
    cx.run_until_parked();
    // Opened again from their paths alone, each comes back as it was left.
    for (name, left) in ["first.pdf", "second.pdf"].into_iter().zip(left) {
        let view = open_laid_out(&host, dir.path(), only_path(name), cx);
        view.update(cx, |view, _| {
            let pdf = pdf_of(view);
            assert_eq!((pdf.mode, pdf.zoom), (left.mode, left.zoom), "{name}");
            assert_eq!(pdf.page, left.spot.page, "{name}");
        });
        if left.mode == super::ReadMode::Book {
            view.update(cx, |view, _| {
                let (page, down) = line_read(view);
                assert_eq!(page, 20);
                assert!((down - 792. / 3.).abs() * 1.5 < 1., "{down} points down page 20");
            });
        }
    }
    assert_eq!(left[0].mode, super::ReadMode::Book);
    assert_eq!((left[1].mode, left[1].spot.page), (super::ReadMode::OnePage, 8));
}

#[gpui_kit::test]
fn a_pdfs_notes_load_as_it_opens_save_once_changed_and_follow_its_bytes_to_another_name(cx: &mut TestAppContext) {
    use super::super::pdf_notes::{Hue, Kind, Note, PagePoint};
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("paper.pdf"), super::super::pdf::tests::pdf(4)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let only_path = |path: &str| FileViewState {
        path: path.into(),
        ..Default::default()
    };
    let view = open_laid_out(&host, dir.path(), only_path("paper.pdf"), cx);
    cx.run_until_parked();
    view.update(cx, |view, cx| {
        let notes = pdf_of(view).notes.notes.as_mut().expect("loaded with the PDF");
        assert!(notes.is_empty());
        let card = Note::new(
            Kind::Spot {
                at: PagePoint::new(2, 100., 200.),
            },
            Hue::Mint,
            None,
        );
        notes.add(card).unwrap();
        view.notes_changed(cx);
    });
    // Closing saves at once, without waiting for the notes to settle.
    view.update(cx, |view, cx| view.retire(cx));
    cx.run_until_parked();
    std::fs::rename(dir.path().join("paper.pdf"), dir.path().join("renamed.pdf")).unwrap();
    let again = open_laid_out(&host, dir.path(), only_path("renamed.pdf"), cx);
    cx.run_until_parked();
    again.update(cx, |view, _| {
        let notes = pdf_of(view).notes.notes.as_ref().expect("loaded");
        assert_eq!(notes.all().len(), 1, "the notes follow the file's bytes");
        assert_eq!((notes.all()[0].page(), notes.all()[0].hue), (Some(2), Hue::Mint));
    });
}

#[gpui_kit::test]
fn switching_the_layout_and_fitting_the_zoom_keep_the_line_read(cx: &mut TestAppContext) {
    use super::super::pdf_layout::{GAP, Zoom};
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("book.pdf"), super::super::pdf::tests::pdf(40)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let state = FileViewState {
        path: "book.pdf".into(),
        ..Default::default()
    };
    let view = open_laid_out(&host, dir.path(), state, cx);
    let draw = |cx: &mut gpui_kit::VisualTestContext| {
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
    };
    // Pages 6 and 7 sit on either side of a spread in a book.
    for read in [6, 7] {
        // The reading line near the bottom of the page, so the next one fills most of the view.
        let before = view.update(cx, |view, _| {
            let canvas = pdf_of(view).canvas.as_mut().unwrap();
            let layout = canvas.layout.as_ref().unwrap();
            let [_, top, _, bottom] = layout.pages[read - 1];
            canvas.scroll_to((0., top + 0.85 * (bottom - top) - GAP));
            line_read(view)
        });
        assert_eq!(before.0, read);
        draw(cx);
        assert_eq!(
            view.update(cx, |view, _| pdf_of(view).page),
            read + 1,
            "the page shown most"
        );
        let changes: [(&str, fn(&mut FileView, &mut Context<FileView>)); 4] = [
            ("book pages", |view, cx| view.set_mode(super::ReadMode::Book, cx)),
            ("fit page", |view, cx| view.zoom_canvas(Zoom::FitPage, None, cx)),
            ("fit width", |view, cx| view.zoom_canvas(Zoom::FitWidth, None, cx)),
            ("continuous", |view, cx| view.set_mode(super::ReadMode::Continuous, cx)),
        ];
        for (change, make) in changes {
            view.update(cx, make);
            draw(cx);
            let (page, down) = view.update(cx, |view, _| line_read(view));
            assert_eq!(page, read, "after {change}");
            assert!((down - before.1).abs() < 1., "after {change}: {down} and {}", before.1);
        }
    }
}

/// Forty pages with an outline: 1 Introduction (page 1) with 1.1 (page 3) and 1.2 Loss functions (392 points down page
/// 5); 2 Shallow networks (page 10, folded) with 2.1 Least squares loss (page 14); 3 Deep networks (page 20, by name).
fn outlined_pdf() -> Vec<u8> {
    let objects = [
        "<< /Type /Outlines /First 84 0 R /Count 3 >>",
        "<< /Title (1 Introduction) /Next 87 0 R /First 85 0 R /Count 2 /Dest [3 0 R /XYZ 0 792 null] >>",
        "<< /Title (1.1 Supervised learning) /Next 86 0 R /Dest [7 0 R /XYZ 0 792 null] >>",
        "<< /Title (1.2 Loss functions) /Dest [11 0 R /XYZ 0 400 null] >>",
        "<< /Title (2 Shallow networks) /Next 89 0 R /First 88 0 R /Count -1 /Dest [21 0 R /XYZ 0 792 null] >>",
        "<< /Title (2.1 Least squares loss) /Dest [29 0 R /XYZ 0 792 null] >>",
        "<< /Title (3 Deep networks) /A << /S /GoTo /D (chapter.3) >> >>",
    ]
    .map(String::from);
    let catalog = "/Outlines 83 0 R /Names << /Dests << /Names [(chapter.3) [41 0 R /Fit]] >> >>";
    super::super::pdf::tests::pdf_with_objects(&[""; 40], catalog, &objects)
}

/// Open the outlined PDF from `saved` (its path filled in), laid out in a 640 px pane.
fn open_outlined(
    host: &gpui_kit::Entity<Host>,
    dir: &std::path::Path,
    saved: FileViewState,
    cx: &mut gpui_kit::VisualTestContext,
) -> gpui_kit::Entity<FileView> {
    std::fs::write(dir.join("book.pdf"), outlined_pdf()).unwrap();
    let saved = FileViewState {
        path: "book.pdf".into(),
        ..saved
    };
    open_laid_out(host, dir, saved, cx)
}

fn row_entries(view: &mut FileView) -> Vec<usize> {
    pdf_of(view).contents.rows.iter().map(|row| row.entry).collect()
}

#[gpui_kit::test]
fn a_contents_entry_jumps_to_its_line_records_history_and_the_current_section_follows_the_reading(
    cx: &mut TestAppContext,
) {
    use super::super::pdf_layout::Spot;
    init(cx);
    let dir = TempDir::new();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open_outlined(&host, dir.path(), FileViewState::default(), cx);
    let draw = |cx: &mut gpui_kit::VisualTestContext| {
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
    };
    view.update_in(cx, |view, window, cx| {
        let contents = &pdf_of(view).contents;
        assert_eq!(contents.outline.len(), 6);
        assert!(!contents.shows(), "closed until the reader opens it");
        view.toggle_contents(window, cx);
        assert!(pdf_of(view).contents.shows());
        // Chapter 2 opens folded, as its outline says.
        assert_eq!(row_entries(view), [0, 1, 2, 3, 5]);
        view.jump_to_entry(2, window, cx);
    });
    draw(cx);
    view.update(cx, |view, _| {
        let (page, down) = line_read(view);
        assert_eq!(page, 5);
        assert!((down - 392.).abs() < 1., "{down} points down page 5");
        let pdf = pdf_of(view);
        assert_eq!(pdf.back_label(), Some("Back to page 1".to_string()));
        assert_eq!(pdf.contents.current_row(pdf.spot(640.)), Some(2), "1.2 marked");
        assert!(pdf.contents.shows(), "beside the pages it stays open");
    });
    // Back returns to the top of page 1, where the introduction is the current section.
    view.update(cx, |view, cx| assert!(view.travel(true, cx)));
    draw(cx);
    view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        assert_eq!(pdf.contents.current_row(pdf.spot(640.)), Some(0));
    });
    // Scrolled into 2.1, folded away: chapter 2's row stands for it.
    view.update(cx, |view, _| pdf_of(view).show(Spot { page: 15, down: 0.5 }));
    draw(cx);
    view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        assert_eq!(pdf.page, 15);
        assert_eq!(pdf.contents.current_row(pdf.spot(640.)), Some(3));
    });
    // Opened again there, the contents unfold chapter 2 to show 2.1 itself.
    view.update_in(cx, |view, window, cx| {
        view.toggle_contents(window, cx);
        view.toggle_contents(window, cx);
        assert_eq!(row_entries(view), [0, 1, 2, 3, 4, 5]);
        let pdf = pdf_of(view);
        assert_eq!(pdf.contents.current_row(pdf.spot(640.)), Some(4));
    });
}

#[gpui_kit::test]
fn filtering_the_contents_keeps_parents_and_the_arrow_keys_and_enter_jump(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open_outlined(&host, dir.path(), FileViewState::default(), cx);
    view.update_in(cx, |view, window, cx| {
        view.toggle_contents(window, cx);
        pdf_of(view).contents.filter_by("LOSS");
        // Both chapters stay, open, around their matches.
        assert_eq!(row_entries(view), [0, 2, 3, 4]);
        assert_eq!(pdf_of(view).contents.chosen, Some(0), "the keys start on the first row");
        for _ in 0..4 {
            assert!(view.contents_key("down", window, cx));
        }
        assert_eq!(pdf_of(view).contents.chosen, Some(3), "and stop at the last");
        assert!(view.contents_key("up", window, cx));
        assert!(view.contents_key("down", window, cx));
        assert!(view.contents_key("enter", window, cx));
        assert_eq!(pdf_of(view).page, 14);
        assert_eq!(pdf_of(view).back_label(), Some("Back to page 1".to_string()));
        // Escape clears the filter; with none, in a wide pane, the key goes on.
        assert!(view.contents_key("escape", window, cx));
        assert_eq!(row_entries(view), [0, 1, 2, 3, 5]);
        assert!(!view.contents_key("escape", window, cx));
        assert!(!view.contents_key("a", window, cx));
    });
}

#[gpui_kit::test]
fn in_a_narrow_pane_the_contents_lie_over_the_pages_and_close_after_a_jump(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open_outlined(&host, dir.path(), FileViewState::default(), cx);
    view.update_in(cx, |view, window, cx| {
        view.width = 640.;
        view.toggle_contents(window, cx);
        let contents = &pdf_of(view).contents;
        assert!(!contents.overlays(640.));
        assert_eq!(
            contents.pushes(640.),
            contents.sidebar.width,
            "beside the pages it takes their room"
        );
        view.width = 380.;
        let contents = &pdf_of(view).contents;
        assert!(contents.overlays(380.));
        assert_eq!(contents.pushes(380.), 0., "over the pages it takes none");
        assert!(contents.width(380.) <= 380. - 48.);
        view.jump_to_entry(5, window, cx);
        let pdf = pdf_of(view);
        assert_eq!(pdf.page, 20, "the named chapter");
        assert!(!pdf.contents.shows(), "closed after the jump");
    });
}

#[gpui_kit::test]
fn the_contents_open_with_a_pdf_only_once_opened_for_it_and_keep_their_width(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open_outlined(&host, dir.path(), FileViewState::default(), cx);
    let saved = view.update_in(cx, |view, window, cx| {
        assert!(!view.snapshot().pdf.unwrap().contents.open);
        view.toggle_contents(window, cx);
        pdf_of(view).contents.sidebar.width = 320.;
        view.snapshot()
    });
    let contents = saved.pdf.unwrap().contents;
    assert!(contents.open);
    assert_eq!(contents.width, 320.);
    let again = open_outlined(&host, dir.path(), saved.clone(), cx);
    again.update(cx, |view, _| {
        let contents = &pdf_of(view).contents;
        assert!(contents.shows(), "opened again, it opens with its contents");
        assert_eq!(contents.sidebar.width, 320.);
    });
    // A PDF without an outline has no contents to open, even with a state that had them open.
    std::fs::write(dir.path().join("plain.pdf"), super::super::pdf::tests::pdf(4)).unwrap();
    let plain = open_laid_out(
        &host,
        dir.path(),
        FileViewState {
            path: "plain.pdf".into(),
            ..saved
        },
        cx,
    );
    plain.update_in(cx, |view, window, cx| {
        assert!(!pdf_of(view).contents.shows());
        view.toggle_contents(window, cx);
        assert!(!pdf_of(view).contents.shows(), "the toggle does nothing");
    });
}

/// Six pages: "loss function" once on page 2, then on page 3 broken over a line and once more after a word hyphenated
/// over a line.
fn find_pdf() -> Vec<u8> {
    super::super::pdf::tests::pdf_pages(&[
        "BT /F1 12 Tf 72 720 Td (Introduction) Tj ET",
        "BT /F1 12 Tf 72 400 Td (The loss function measures) Tj 0 -16 Td (how wrong a model is.) Tj ET",
        "BT /F1 12 Tf 72 400 Td (A loss) Tj 0 -16 Td (function again, and a gener-) Tj 0 -16 Td (alized loss function.) Tj ET",
        "",
        "",
        "",
    ])
}

/// Open `bytes` as `name`, laid out in a 640 px pane, its first page's text read.
fn open_for_find(
    host: &gpui_kit::Entity<Host>,
    dir: &std::path::Path,
    name: &str,
    bytes: Vec<u8>,
    cx: &mut gpui_kit::VisualTestContext,
) -> gpui_kit::Entity<FileView> {
    std::fs::write(dir.join(name), bytes).unwrap();
    let saved = FileViewState {
        path: name.into(),
        ..Default::default()
    };
    let view = open_laid_out(host, dir, saved, cx);
    first_page_read(&view, cx);
    view
}

/// Type `typed` in the find bar's field and let the pause pass.
fn find_typed(view: &gpui_kit::Entity<FileView>, typed: &str, cx: &mut gpui_kit::VisualTestContext) {
    view.update(cx, |view, cx| view.find_typed(typed.into(), cx));
    cx.executor().advance_clock(super::pdf_find::PAUSE);
    cx.run_until_parked();
}

#[gpui_kit::test]
fn find_counts_tints_and_steps_round_the_matches_records_one_jump_and_closing_clears_the_tints(
    cx: &mut TestAppContext,
) {
    init(cx);
    let dir = TempDir::new();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open_for_find(&host, dir.path(), "find.pdf", find_pdf(), cx);
    let mark = |page, glyph| super::super::reader::Mark { page, glyph };
    let selection = Some((mark(0, 0), mark(0, 4)));
    let start = view.update_in(cx, |view, window, cx| {
        pdf_of(view).canvas.as_mut().unwrap().selection = selection;
        view.open_find(window, cx);
        let pdf = pdf_of(view);
        assert!(pdf.find.open && pdf.find.field.is_some());
        pdf.spot(640.)
    });
    cx.run_until_parked();
    // Typed in pieces: nothing is searched until typing pauses, and one letter searches nothing.
    view.update(cx, |view, cx| view.find_typed("l".into(), cx));
    cx.executor().advance_clock(super::pdf_find::PAUSE);
    cx.run_until_parked();
    assert_eq!(view.update(cx, |view, _| pdf_of(view).find.label()), "");
    view.update(cx, |view, cx| view.find_typed("Loss".into(), cx));
    cx.executor().advance_clock(super::pdf_find::PAUSE / 2);
    view.update(cx, |view, cx| view.find_typed("Loss  FUNCTION".into(), cx));
    cx.executor().advance_clock(super::pdf_find::PAUSE / 2);
    cx.run_until_parked();
    assert!(
        view.update(cx, |view, _| pdf_of(view).find.find.matches().is_none()),
        "still typing"
    );
    cx.executor().advance_clock(super::pdf_find::PAUSE);
    cx.run_until_parked();
    let colours = crate::ui::find_bar::mark_colors();
    view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        assert_eq!(
            pdf.find.label(),
            "1 of 3",
            "across the line break and past the hyphenated word"
        );
        let pages: Vec<usize> = pdf
            .find
            .find
            .matches()
            .unwrap()
            .hits()
            .iter()
            .map(|hit| hit.page)
            .collect();
        assert_eq!(pages, [1, 2, 2]);
        // The first match came into view, as a jump Back returns from; the selection stays.
        assert_eq!(pdf.back_label().as_deref(), Some("Back to page 1"));
        let canvas = pdf.canvas.as_ref().unwrap();
        assert_eq!(canvas.selection, selection);
        let tints = pdf.find.tints_on(
            1,
            &canvas.texts[&1].glyphs,
            Some(&canvas.texts[&1].blocks),
            Theme::Light,
        );
        assert_eq!(tints.len(), 1);
        assert_eq!(tints[0].1, colours.1, "the match shown, in the stronger colour");
        // On Dark pages the same match takes Dark's stronger tint.
        let dark = pdf
            .find
            .tints_on(1, &canvas.texts[&1].glyphs, Some(&canvas.texts[&1].blocks), Theme::Dark);
        assert_eq!(dark[0].1, Theme::Dark.find().1);
    });
    // Next and previous go round at the ends; only the first jump was recorded.
    view.update(cx, |view, cx| {
        view.step_find(1, cx);
        view.step_find(1, cx);
    });
    cx.run_until_parked();
    view.update(cx, |view, cx| {
        assert_eq!(pdf_of(view).find.label(), "3 of 3");
        view.step_find(1, cx);
        assert_eq!(pdf_of(view).find.label(), "1 of 3");
        view.step_find(-1, cx);
        assert_eq!(pdf_of(view).find.label(), "3 of 3");
    });
    cx.run_until_parked();
    view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        let canvas = pdf.canvas.as_ref().unwrap();
        let tints = pdf.find.tints_on(
            2,
            &canvas.texts[&2].glyphs,
            Some(&canvas.texts[&2].blocks),
            Theme::Light,
        );
        // "loss" and "function" on two lines, then the last match on one, the stronger.
        assert_eq!(
            tints.iter().map(|(_, colour)| *colour).collect::<Vec<_>>(),
            [colours.0, colours.0, colours.1]
        );
        assert_eq!(canvas.selection, selection);
    });
    view.update(cx, |view, cx| {
        assert!(view.travel(true, cx), "back to where reading was");
        assert_eq!(pdf_of(view).spot(640.), start);
        assert!(!view.travel(true, cx), "one jump for the whole find");
    });
    // The list's rows go there; Escape closes the bar and clears the tints, and the text stays for the next ⌘F.
    view.update_in(cx, |view, window, cx| {
        view.toggle_find_list(cx);
        assert!(view.find_key("down", false, window, cx));
        assert_eq!(pdf_of(view).find.chosen, Some(2), "the last row is as far as it goes");
        assert!(view.find_key("up", false, window, cx));
        assert_eq!(pdf_of(view).find.chosen, Some(1), "from the match shown, the row above");
        assert!(view.find_key("enter", false, window, cx));
        assert_eq!(pdf_of(view).find.label(), "2 of 3");
        assert!(view.find_key("escape", false, window, cx));
        let pdf = pdf_of(view);
        assert!(!pdf.find.open && !pdf.find.list);
        assert!(pdf.find.find.matches().is_none());
        let canvas = pdf.canvas.as_ref().unwrap();
        assert!(
            pdf.find
                .tints_on(
                    1,
                    &canvas.texts[&1].glyphs,
                    Some(&canvas.texts[&1].blocks),
                    Theme::Light
                )
                .is_empty()
        );
        view.open_find(window, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        view.update(cx, |view, _| pdf_of(view).find.label()),
        "1 of 3",
        "searched again"
    );
    find_typed(&view, "zzzz", cx);
    assert_eq!(view.update(cx, |view, _| pdf_of(view).find.label()), "No results");
}

#[gpui_kit::test]
fn find_in_a_pdf_without_text_says_it_has_none(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open_for_find(&host, dir.path(), "scan.pdf", super::super::pdf::tests::pdf(3), cx);
    view.update_in(cx, |view, window, cx| view.open_find(window, cx));
    cx.run_until_parked();
    find_typed(&view, "loss", cx);
    view.update(cx, |view, _| {
        let find = &pdf_of(view).find;
        assert!(find.find.no_text());
        assert_eq!(find.label(), "", "the line under the field says it instead of a count");
    });
}

/// How far down the canvas's view page `page` (from 1) starts: under the toolbar while it is less than its height.
fn page_top_in_view(view: &mut FileView, page: usize) -> f32 {
    let canvas = pdf_of(view).canvas.as_ref().expect("the canvas opened");
    canvas.layout.as_ref().expect("laid out").pages[page - 1][1] - canvas.scrolled().1
}

#[gpui_kit::test]
fn every_jump_lands_below_the_toolbar_go_to_page_link_back_contents_and_find(cx: &mut TestAppContext) {
    use super::super::pdf_layout::GAP;
    use super::pdf_toolbar::TOOLBAR;
    init(cx);
    let dir = TempDir::new();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    std::fs::write(dir.path().join("book.pdf"), linked_pdf()).unwrap();
    let saved = FileViewState {
        path: "book.pdf".into(),
        ..Default::default()
    };
    let view = open_laid_out(&host, dir.path(), saved, cx);
    first_page_read(&view, cx);
    let draw = |view: &gpui_kit::Entity<FileView>, cx: &mut gpui_kit::VisualTestContext| {
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
    };
    let below = TOOLBAR + GAP;
    // Opened at the top, the first page starts whole below the toolbar.
    view.update(cx, |view, _| assert_eq!(page_top_in_view(view, 1), below));
    // Going to a page brings its top just below the toolbar.
    view.update(cx, |view, cx| view.go_to(12, cx));
    draw(&view, cx);
    view.update(cx, |view, _| {
        assert_eq!(page_top_in_view(view, 12), below);
        assert_eq!(pdf_of(view).page, 12, "the page shown most below the toolbar");
    });
    // Back returns to the first page's top, below the toolbar.
    view.update(cx, |view, cx| assert!(view.travel(true, cx)));
    draw(&view, cx);
    view.update(cx, |view, _| assert_eq!(page_top_in_view(view, 1), below));
    // Reading a line part way down page 1, a link goes to page 30's top below the toolbar, and Back returns to the
    // line read, at the same place in the view.
    let target = view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_mut().unwrap();
        canvas.scroll_to((0., 150.));
        canvas.texts[&0].links[0].target.clone()
    });
    let read = view.update(cx, |view, cx| {
        let read = line_read(view);
        view.follow(target, cx);
        read
    });
    draw(&view, cx);
    view.update(cx, |view, _| assert_eq!(page_top_in_view(view, 30), below));
    view.update(cx, |view, cx| assert!(view.travel(true, cx)));
    draw(&view, cx);
    view.update(cx, |view, _| {
        let (page, down) = line_read(view);
        assert_eq!(page, read.0);
        assert!((down - read.1).abs() < 0.5, "{down} and {}", read.1);
        let scrolled = pdf_of(view).canvas.as_ref().unwrap().scrolled().1;
        assert!((scrolled - 150.).abs() < 0.5, "{scrolled}");
    });
    // A contents entry 392 points down page 5 lands on the reading line, below the toolbar.
    let outlined = open_outlined(&host, dir.path(), FileViewState::default(), cx);
    outlined.update_in(cx, |view, window, cx| {
        view.toggle_contents(window, cx);
        view.jump_to_entry(2, window, cx);
    });
    draw(&outlined, cx);
    outlined.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        let (_, line) = canvas.layout.as_ref().unwrap().place(4, 0., 392.);
        assert!((line - canvas.scrolled().1 - below).abs() < 0.5);
    });
    // A find match comes into view below the toolbar, and out from under the find bar docked under it.
    let found = open_for_find(&host, dir.path(), "find.pdf", find_pdf(), cx);
    found.update_in(cx, |view, window, cx| view.open_find(window, cx));
    cx.run_until_parked();
    find_typed(&found, "loss function", cx);
    found.update(cx, |view, _| {
        let pdf = pdf_of(view);
        assert_eq!(pdf.find.label(), "1 of 3");
        let hit = pdf.find.find.matches().unwrap().current_hit().unwrap().clone();
        let canvas = pdf.canvas.as_ref().unwrap();
        let lines = super::super::reader::line_boxes(&canvas.texts[&hit.page].glyphs, hit.first, hit.last);
        let layout = canvas.layout.as_ref().unwrap();
        let (scroll_x, scroll_y) = canvas.scrolled();
        let (left, top) = layout.place(hit.page, lines[0][0], lines[0][1]);
        let (right, _) = layout.place(hit.page, lines[0][2], lines[0][3]);
        let (top, left, right) = (top - scroll_y, left - scroll_x, right - scroll_x);
        assert!(top > below, "the match at {top} lies below the toolbar");
        let covered = pdf.find.covered(canvas.view_size(640.));
        assert!(covered[1] >= TOOLBAR, "the bar docks under the toolbar: {covered:?}");
        assert!(
            top >= covered[3] || right <= covered[0] || left >= covered[2],
            "the match at {top} is not under the bar {covered:?}"
        );
    });
}

#[gpui_kit::test]
fn the_view_menu_sets_the_layout_zoom_theme_and_contents_and_checks_the_ones_shown(cx: &mut TestAppContext) {
    use super::super::pdf_layout::Zoom;
    use super::ReadMode;
    use super::pdf_toolbar::{Fit, ViewItem, ViewItem as V, view_groups};
    init(cx);
    let dir = TempDir::new();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open_outlined(&host, dir.path(), FileViewState::default(), cx);
    let draw = |cx: &mut gpui_kit::VisualTestContext| {
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
    };
    let items = |view: &mut FileView, fit: Fit| -> Vec<(ViewItem, bool)> {
        view_groups(pdf_of(view), fit, super::PdfFocus::Unavailable)
            .into_iter()
            .flat_map(|(_, items)| items)
            .collect()
    };
    let checked = |view: &mut FileView| -> Vec<ViewItem> {
        items(view, Fit::Full)
            .into_iter()
            .filter_map(|(item, checked)| checked.then_some(item))
            .collect()
    };
    let choose = |item: ViewItem, cx: &mut gpui_kit::VisualTestContext| {
        view.update_in(cx, |view, window, cx| {
            pdf_of(view).view_menu = true;
            view.choose_view(item, window, cx);
            assert!(!pdf_of(view).view_menu, "choosing {item:?} closes the menu");
        });
        draw(cx);
    };
    view.update(cx, |view, _| {
        assert_eq!(
            checked(view),
            [
                V::Layout(ReadMode::Continuous),
                V::Zoom(Zoom::FitWidth),
                V::Theme(Theme::Light)
            ]
        );
        let all: Vec<ViewItem> = items(view, Fit::Full).into_iter().map(|(item, _)| item).collect();
        assert!(all.contains(&V::Contents), "a PDF with an outline offers its contents");
        assert!(
            !all.contains(&V::ZoomIn) && !all.contains(&V::ZoomOut),
            "zoom in and out are on the toolbar"
        );
        let compact: Vec<ViewItem> = items(view, Fit::Compact).into_iter().map(|(item, _)| item).collect();
        assert!(
            compact.contains(&V::ZoomIn) && compact.contains(&V::ZoomOut),
            "in a narrow row they move here"
        );
    });
    choose(V::Layout(ReadMode::Book), cx);
    assert_eq!(view.update(cx, |view, _| pdf_of(view).mode), ReadMode::Book);
    choose(V::Zoom(Zoom::FitPage), cx);
    assert_eq!(view.update(cx, |view, _| pdf_of(view).zoom), Zoom::FitPage);
    choose(V::Zoom(Zoom::Scale(1.)), cx);
    view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        assert_eq!(pdf.zoom, Zoom::Scale(1.));
        assert_eq!(pdf.canvas.as_ref().unwrap().layout.as_ref().unwrap().scale, 1.);
    });
    choose(V::ZoomIn, cx);
    assert_eq!(view.update(cx, |view, _| pdf_of(view).zoom), Zoom::Scale(1.1));
    choose(V::ZoomOut, cx);
    assert_eq!(view.update(cx, |view, _| pdf_of(view).zoom), Zoom::Scale(1.));
    choose(V::Theme(Theme::Sepia), cx);
    choose(V::Contents, cx);
    view.update(cx, |view, _| {
        assert_eq!(pdf_of(view).theme, Theme::Sepia);
        assert!(pdf_of(view).contents.shows());
        assert_eq!(
            checked(view),
            [
                V::Layout(ReadMode::Book),
                V::Zoom(Zoom::Scale(1.)),
                V::Theme(Theme::Sepia),
                V::Contents
            ]
        );
    });
    // One page at a time has no zoom to choose.
    choose(V::Layout(ReadMode::OnePage), cx);
    view.update(cx, |view, _| {
        assert_eq!(pdf_of(view).mode, ReadMode::OnePage);
        let groups = view_groups(pdf_of(view), Fit::Compact, super::PdfFocus::Unavailable);
        assert!(groups.iter().all(|(name, _)| *name != Some("Zoom")));
    });
    // A PDF without an outline offers no contents.
    std::fs::write(dir.path().join("plain.pdf"), super::super::pdf::tests::pdf(4)).unwrap();
    let saved = FileViewState {
        path: "plain.pdf".into(),
        ..Default::default()
    };
    let plain = open_laid_out(&host, dir.path(), saved, cx);
    plain.update(cx, |view, _| {
        assert!(items(view, Fit::Full).iter().all(|(item, _)| *item != V::Contents));
    });
}

/// Open `name` in `dir` as the window's own view, `wide` by 600, and draw it until its canvas has laid the pages out
/// and the toolbar shows.
fn open_drawn<'a>(
    dir: &std::path::Path,
    name: &str,
    wide: f32,
    cx: &'a mut TestAppContext,
) -> (gpui_kit::Entity<FileView>, &'a mut gpui_kit::VisualTestContext) {
    let place = place(dir);
    let saved = FileViewState {
        path: name.into(),
        ..Default::default()
    };
    let mut made = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| FileView::restore(place, saved, Arc::new(|| true), window, cx));
        made = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let view = made.expect("the view is made with its window");
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(wide), gpui_kit::px(600.)));
    for _ in 0..400 {
        cx.run_until_parked();
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let laid_out = view.update(cx, |view, _| {
            matches!(&view.state, State::Ready { body: Body::Pdf(pdf), .. }
                if pdf.canvas.as_ref().is_some_and(|canvas| canvas.layout.is_some()))
        });
        if laid_out && cx.debug_bounds("pdf-zoom").is_some() {
            return (view, cx);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the PDF never laid out");
}

#[gpui_kit::test]
fn in_a_narrow_pane_the_toolbar_keeps_one_row_and_moves_zoom_out_and_in_into_the_view_menu(cx: &mut TestAppContext) {
    use super::super::pdf_layout::{GAP, Zoom};
    use super::pdf_toolbar::{TOOLBAR, ViewItem};
    init(cx);
    let dir = TempDir::new();
    // An outline, and a page field long enough for the narrow row: "Page 40 of 40" with the contents button.
    std::fs::write(dir.path().join("book.pdf"), outlined_pdf()).unwrap();
    let (view, cx) = open_drawn(dir.path(), "book.pdf", 300., cx);
    let bounds = |cx: &mut gpui_kit::VisualTestContext, name: &'static str| cx.debug_bounds(name);
    let toolbar = bounds(cx, "pdf-toolbar").expect("the toolbar shows");
    assert_eq!(f32::from(toolbar.size.height), TOOLBAR, "one row");
    for kept in ["pdf-page-number", "pdf-zoom", "pdf-view"] {
        let control = bounds(cx, kept).unwrap_or_else(|| panic!("{kept} stays"));
        assert!(toolbar.contains(&control.center()), "{kept} in the toolbar's row");
    }
    assert!(bounds(cx, "pdf-zoom-out").is_none() && bounds(cx, "pdf-zoom-in").is_none());
    // The View menu has them instead.
    view.update(cx, |view, cx| {
        pdf_of(view).view_menu = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(bounds(cx, "pdf-view-zoom-in").is_some() && bounds(cx, "pdf-view-zoom-out").is_some());
    view.update_in(cx, |view, window, cx| view.choose_view(ViewItem::ZoomIn, window, cx));
    cx.run_until_parked();
    assert_ne!(view.update(cx, |view, _| pdf_of(view).zoom), Zoom::FitWidth);
    // Wide, every control shows in the row and the menu leaves zoom in and out to it.
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(600.)));
    view.update(cx, |view, cx| {
        pdf_of(view).view_menu = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(bounds(cx, "pdf-zoom-out").is_some() && bounds(cx, "pdf-zoom-in").is_some());
    assert!(bounds(cx, "pdf-view-zoom-in").is_none());
    // Fit page fits a page gone to whole in the view below the toolbar.
    view.update_in(cx, |view, window, cx| {
        view.choose_view(ViewItem::Zoom(Zoom::FitPage), window, cx)
    });
    cx.run_until_parked();
    view.update(cx, |view, cx| view.go_to(3, cx));
    for _ in 0..3 {
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }
    view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        let (_, high) = canvas.view_size(1200.);
        let [_, top, _, bottom] = canvas.layout.as_ref().unwrap().pages[2];
        let scrolled = canvas.scrolled().1;
        assert_eq!(top - scrolled, TOOLBAR + GAP, "its top just below the toolbar");
        assert!(
            bottom - scrolled <= high - GAP + 0.5,
            "its foot at {} in a {high} view",
            bottom - scrolled
        );
    });
    // The find bar docks under the toolbar's right.
    view.update_in(cx, |view, window, cx| view.open_find(window, cx));
    cx.run_until_parked();
    let toolbar = bounds(cx, "pdf-toolbar").unwrap();
    let find = bounds(cx, "pdf-find").expect("the find bar shows");
    assert!(find.top() >= toolbar.bottom(), "{find:?} under {toolbar:?}");
    assert!(find.right() > toolbar.right() - gpui_kit::px(16.), "on its right");
}

/// Focus reading, as the window sets it: offered, the View menu ends with it and its keys; on, the header goes, the
/// toolbar stays whole with an Exit button at its end, and Escape on the page closes the View menu before it goes on.
#[gpui_kit::test]
fn focus_reading_drops_the_header_and_ends_the_toolbar_with_exit_while_the_view_menu_offers_it(
    cx: &mut TestAppContext,
) {
    use super::PdfFocus;
    use super::pdf_toolbar::{Fit, ViewItem, view_groups};
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("book.pdf"), outlined_pdf()).unwrap();
    let (view, cx) = open_drawn(dir.path(), "book.pdf", 720., cx);
    let set = |focus: PdfFocus, cx: &mut gpui_kit::VisualTestContext| {
        view.update(cx, |view, cx| {
            view.pdf_focus.set(focus);
            cx.notify();
        });
        cx.run_until_parked();
    };
    let offered = |view: &mut FileView, focus: PdfFocus| -> Option<bool> {
        view_groups(pdf_of(view), Fit::Full, focus)
            .into_iter()
            .flat_map(|(_, items)| items)
            .find_map(|(item, checked)| (item == ViewItem::FocusReading).then_some(checked))
    };
    // A Files tool in its own window offers none.
    view.update(cx, |view, _| assert_eq!(offered(view, PdfFocus::Unavailable), None));
    assert!(cx.debug_bounds("file-header").is_some());
    assert!(cx.debug_bounds("pdf-exit-focus").is_none());
    set(PdfFocus::Off, cx);
    view.update(cx, |view, _| assert_eq!(offered(view, PdfFocus::Off), Some(false)));
    view.update(cx, |view, cx| {
        pdf_of(view).view_menu = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("pdf-view-focus-reading").is_some(),
        "the menu's last row"
    );
    set(PdfFocus::On, cx);
    view.update(cx, |view, _| assert_eq!(offered(view, PdfFocus::On), Some(true)));
    assert!(cx.debug_bounds("file-header").is_none(), "no header");
    let toolbar = cx.debug_bounds("pdf-toolbar").expect("the toolbar stays");
    let exit = cx.debug_bounds("pdf-exit-focus").expect("Exit ends the toolbar");
    let view_button = cx.debug_bounds("pdf-view").unwrap();
    assert!(toolbar.contains(&exit.center()) && exit.left() >= view_button.right());
    for kept in [
        "pdf-page-number",
        "pdf-zoom",
        "pdf-zoom-in",
        "pdf-zoom-out",
        "pdf-find-button",
    ] {
        if let Some(control) = cx.debug_bounds(kept) {
            assert!(toolbar.contains(&control.center()), "{kept} in the toolbar's row");
        }
    }
    // Escape on the page closes the open View menu first, and goes no further.
    view.update_in(cx, |view, window, cx| view.focus_pdf(window, cx));
    cx.simulate_keystrokes("escape");
    assert!(
        !view.update(cx, |view, _| pdf_of(view).view_menu),
        "Escape closed the menu"
    );
    // Escape in the find field closes find.
    view.update_in(cx, |view, window, cx| view.open_find(window, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!view.update(cx, |view, _| pdf_of(view).find.open), "Escape closed find");
    set(PdfFocus::Off, cx);
    assert!(cx.debug_bounds("file-header").is_some(), "the header returns");
    assert!(cx.debug_bounds("pdf-exit-focus").is_none());
}

#[gpui_kit::test]
fn escape_in_the_page_field_closes_only_the_field_and_the_next_one_goes_on(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("book.pdf"), outlined_pdf()).unwrap();
    let (view, cx) = open_drawn(dir.path(), "book.pdf", 720., cx);
    let takes = |view: &gpui_kit::Entity<FileView>, cx: &mut gpui_kit::VisualTestContext| {
        cx.update(|window, cx| view.read(cx).pdf_takes_escape(window, cx))
    };
    view.update_in(cx, |view, window, cx| view.focus_pdf(window, cx));
    assert!(!takes(&view, cx), "a bare page leaves Escape to the window");
    view.update_in(cx, |view, window, cx| view.start_goto(window, cx));
    cx.run_until_parked();
    assert!(takes(&view, cx), "the open page field keeps Escape");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(
        view.update(cx, |view, _| pdf_of(view).goto.is_none()),
        "Escape closed the field"
    );
    assert!(!takes(&view, cx), "the second Escape is the window's");
    // Find stays ahead of nothing here: with both open, the field in focus closes first and find stays.
    view.update_in(cx, |view, window, cx| view.open_find(window, cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.start_goto(window, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(view.update(cx, |view, _| pdf_of(view).goto.is_none() && pdf_of(view).find.open));
    assert!(takes(&view, cx), "the find bar still holds the next Escape");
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

/// The images freed from the GPU so far on this test's thread.
fn freed() -> usize {
    super::pdf_canvas::FREED.with(std::cell::Cell::get)
}

/// Draw one page at a time until the page asked for has drawn and its turn over is done; its images, weakly.
fn one_page_drawn(
    view: &gpui_kit::Entity<FileView>,
    cx: &mut gpui_kit::VisualTestContext,
) -> Vec<std::sync::Weak<gpui_kit::RenderImage>> {
    for _ in 0..400 {
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
        let drawn = view.update(cx, |view, _| {
            pdf_of(view)
                .drawn
                .as_ref()
                .map(|(sheets, _)| sheets.iter().map(|sheet| Arc::downgrade(&sheet.image)).collect())
        });
        if let Some(images) = drawn {
            cx.executor().advance_clock(super::FLIP * 2);
            cx.run_until_parked();
            view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
            return images;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the page never drew one page at a time");
}

/// The images of `seen` still held by anyone, each once.
fn live(seen: &[std::sync::Weak<gpui_kit::RenderImage>]) -> usize {
    let mut live: Vec<Arc<gpui_kit::RenderImage>> = Vec::new();
    for image in seen.iter().filter_map(std::sync::Weak::upgrade) {
        if !live.iter().any(|kept| Arc::ptr_eq(kept, &image)) {
            live.push(image);
        }
    }
    live.len()
}

#[gpui_kit::test]
fn one_page_at_a_time_holds_only_the_page_it_shows_and_frees_the_rest_through_turns_themes_and_widths(
    cx: &mut TestAppContext,
) {
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("pages.pdf"), super::super::pdf::tests::pdf(120)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let saved = FileViewState {
        path: "pages.pdf".into(),
        ..Default::default()
    };
    let view = open_laid_out(&host, dir.path(), saved, cx);
    view.update(cx, |view, cx| view.set_mode(super::ReadMode::OnePage, cx));
    let freed_before = freed();
    let mut seen = one_page_drawn(&view, cx);
    let themes = [Theme::Sepia, Theme::Dark, Theme::Light];
    for turn in 0..100 {
        view.update(cx, |view, cx| match turn % 10 {
            4 => view.set_page_theme(themes[turn / 10 % 3], cx),
            7 => {
                view.width = 600. + (turn / 10) as f32 * 7.;
                cx.notify();
            }
            _ => view.turn(1, cx),
        });
        seen.extend(one_page_drawn(&view, cx));
    }
    let drawn = seen.len();
    assert!(drawn > 100, "every turn, theme and width drew again: {drawn}");
    assert_eq!(live(&seen), 1, "only the page shown is held");
    assert!(
        freed() - freed_before >= drawn - 1,
        "each page let go left the GPU: {} of {}",
        freed() - freed_before,
        drawn - 1
    );
    // On the canvas one page at a time keeps nothing; and the view going frees what it held.
    view.update(cx, |view, cx| view.set_mode(super::ReadMode::Continuous, cx));
    view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
    assert_eq!(live(&seen), 0);
}

#[gpui_kit::test]
fn thirty_theme_changes_free_every_drawing_of_the_themes_left(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("pages.pdf"), super::super::pdf::tests::pdf(3)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let saved = FileViewState {
        path: "pages.pdf".into(),
        ..Default::default()
    };
    let view = open_laid_out(&host, dir.path(), saved, cx);
    all_shown_drawn(&view, cx);
    let freed_before = freed();
    let mut left = Vec::new();
    for n in 0..30 {
        let theme = [Theme::Sepia, Theme::Dark, Theme::Light][n % 3];
        view.update(cx, |view, cx| {
            let canvas = pdf_of(view).canvas.as_ref().unwrap();
            left.extend(
                canvas
                    .shown
                    .iter()
                    .filter_map(|(_, _, image)| image.as_ref().map(Arc::downgrade)),
            );
            view.set_page_theme(theme, cx);
        });
        all_shown_drawn(&view, cx);
        view.update(cx, |view, _| {
            let canvas = pdf_of(view).canvas.as_ref().unwrap();
            assert!(canvas.drawn_keys().iter().all(|key| key.theme == theme));
            assert!(canvas.retired.is_empty(), "the next frame freed what the change let go");
        });
    }
    assert!(left.len() >= 30);
    assert_eq!(live(&left), 0, "no drawing of a theme left is held");
    assert!(freed() - freed_before >= left.len(), "each left the GPU");
}

/// The primary button is down again when a test ends, whatever it asserted.
struct ButtonDownAgain;

impl Drop for ButtonDownAgain {
    fn drop(&mut self) {
        super::pdf_canvas::BUTTON_UP.with(|up| up.set(false));
    }
}

#[gpui_kit::test]
fn a_drag_whose_release_never_comes_ends_once_the_button_is_up_or_the_window_goes_inactive(cx: &mut TestAppContext) {
    use gpui_kit::{Bounds, point, px, size};
    init(cx);
    let _down = ButtonDownAgain;
    let dir = TempDir::new();
    std::fs::write(dir.path().join("passage.pdf"), passage_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let saved = FileViewState {
        path: "passage.pdf".into(),
        ..Default::default()
    };
    let view = open_laid_out(&host, dir.path(), saved, cx);
    first_page_read(&view, cx);
    // Where the view is scrolled to at first, and the "S" of "Shallow" in it.
    let (top, press) = view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_mut().unwrap();
        canvas
            .view
            .set(Some(Bounds::new(point(px(0.), px(0.)), size(px(640.), px(800.)))));
        let [left, top, _, bottom] = canvas.texts[&0]
            .glyphs
            .iter()
            .find(|glyph| glyph.text == "S")
            .unwrap()
            .rect;
        let (x, y) = canvas.layout.as_ref().unwrap().place(0, left + 1., (top + bottom) / 2.);
        let (scroll_x, scroll_y) = canvas.scrolled();
        ((scroll_x, scroll_y), point(px(x - scroll_x), px(y - scroll_y)))
    });
    let tick = |cx: &mut gpui_kit::VisualTestContext| {
        cx.executor().advance_clock(std::time::Duration::from_millis(34));
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
    };
    let state = |cx: &mut gpui_kit::VisualTestContext| {
        view.update(cx, |view, _| {
            let canvas = pdf_of(view).canvas.as_ref().unwrap();
            let (selecting, scrolling) = canvas.drag_state();
            (selecting, scrolling, canvas.scrolled().1, canvas.selection)
        })
    };
    // Pressed on the text and held below the view: it scrolls.
    view.update_in(cx, |view, window, cx| {
        view.select_on_canvas(press, true, false, window, cx);
        view.select_on_canvas(point(px(320.), px(820.)), false, false, window, cx);
    });
    for _ in 0..10 {
        tick(cx);
    }
    let (selecting, scrolling, scrolled, _) = state(cx);
    assert!(selecting && scrolling && scrolled > 0.);
    // The button comes up where the view never hears it: the next tick ends the drag, which scrolls no more.
    super::pdf_canvas::BUTTON_UP.with(|up| up.set(true));
    tick(cx);
    let (selecting, scrolling, stopped, selection) = state(cx);
    assert!(!selecting && !scrolling, "the drag ended");
    let (from, to) = selection.expect("the selection stays as it reached");
    assert!(from != to && from.page == 0);
    for _ in 0..30 {
        tick(cx);
    }
    assert_eq!(state(cx).2, stopped, "and the view stays where it was");
    // Pressed and held at the edge again, then the window goes inactive (another app took the release).
    super::pdf_canvas::BUTTON_UP.with(|up| up.set(false));
    view.update(cx, |view, _| pdf_of(view).canvas.as_ref().unwrap().scroll_to(top));
    view.update_in(cx, |view, window, cx| {
        window.activate_window();
        view.select_on_canvas(press, true, false, window, cx);
        view.select_on_canvas(point(px(320.), px(820.)), false, false, window, cx);
    });
    cx.run_until_parked();
    tick(cx);
    assert!(state(cx).0, "dragging again");
    cx.deactivate_window();
    let (selecting, scrolling, ..) = state(cx);
    assert!(!selecting && !scrolling, "the window going inactive ended it");
}

/// The process's physical footprint, in MB.
#[cfg(target_os = "macos")]
fn footprint_mb() -> f64 {
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
    }
    // `rusage_info_v2`: after a 16-byte id and seven counters, `ri_phys_footprint`.
    let mut info = [0u64; 64];
    // SAFETY: flavor 2 (RUSAGE_INFO_V2) writes 168 bytes, inside the 512 given.
    let read = unsafe { proc_pid_rusage(std::process::id() as i32, 2, info.as_mut_ptr()) };
    assert_eq!(read, 0, "the footprint reads");
    info[9] as f64 / 1_048_576.
}

/// Set PDF_SAMPLE to a 621-page PDF larger than the connection limit.
#[gpui_kit::test]
#[ignore]
fn local_pdf_limit_allows_a_large_book_to_lay_out(cx: &mut TestAppContext) {
    let Ok(book) = std::env::var("PDF_SAMPLE") else {
        return;
    };
    let book = std::path::PathBuf::from(book);
    assert!(book.metadata().unwrap().len() > output_files::MAX_PDF);
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let saved = FileViewState {
        path: book.file_name().unwrap().to_str().unwrap().into(),
        ..Default::default()
    };
    let view = open_laid_out(&host, book.parent().unwrap(), saved, cx);
    view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        assert_eq!(pdf.pages, Some(621));
        assert!(pdf.canvas.as_ref().is_some_and(|canvas| canvas.layout.is_some()));
    });
}

/// A hundred pages turned one page at a time on a real book barely grows the process: each page let go is freed.
/// `PDF_SAMPLE=book.pdf cargo test -p nexus-desktop-side -- one_page_footprint --ignored --nocapture`.
#[cfg(target_os = "macos")]
#[gpui_kit::test]
#[ignore]
fn one_page_footprint_stays_flat_over_a_hundred_turns_of_a_real_book(cx: &mut TestAppContext) {
    let Ok(book) = std::env::var("PDF_SAMPLE") else {
        return;
    };
    init(cx);
    let book = std::path::PathBuf::from(book);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let saved = FileViewState {
        path: book.file_name().unwrap().to_str().unwrap().into(),
        ..Default::default()
    };
    let view = open_laid_out(&host, book.parent().unwrap(), saved, cx);
    view.update(cx, |view, cx| {
        view.set_mode(super::ReadMode::OnePage, cx);
        view.go_to(40, cx);
    });
    for _ in 0..5 {
        view.update(cx, |view, cx| view.turn(1, cx));
        one_page_drawn(&view, cx);
    }
    let before = footprint_mb();
    for turn in 0..100 {
        view.update(cx, |view, cx| view.turn(1, cx));
        one_page_drawn(&view, cx);
        if turn % 25 == 24 {
            println!("after {} turns: {:+.0} MB", turn + 1, footprint_mb() - before);
        }
    }
    let grown = footprint_mb() - before;
    println!("a hundred turns: {grown:+.0} MB");
    assert!(grown < 150., "grew {grown:.0} MB over a hundred turns");
}

/// What the reader holds in page images, and the process's footprint, while the whole of a real book scrolls past at
/// Fit width in a 640 by 800 pane, half a view at a time.
/// `PDF_SAMPLE=book.pdf cargo test --release -p nexus-desktop-side -- whole_book_scroll_memory --ignored --nocapture`.
#[cfg(target_os = "macos")]
#[gpui_kit::test]
#[ignore]
fn whole_book_scroll_memory(cx: &mut TestAppContext) {
    use gpui_kit::{Bounds, point, px, size};
    let Ok(book) = std::env::var("PDF_SAMPLE") else {
        return;
    };
    init(cx);
    let book = std::path::PathBuf::from(book);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let saved = FileViewState {
        path: book.file_name().unwrap().to_str().unwrap().into(),
        ..Default::default()
    };
    let before = footprint_mb();
    let started = std::time::Instant::now();
    let view = open_laid_out(&host, book.parent().unwrap(), saved, cx);
    let laid_out = started.elapsed().as_secs_f64() * 1000.;
    view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_mut().unwrap();
        canvas
            .view
            .set(Some(Bounds::new(point(px(0.), px(0.)), size(px(640.), px(800.)))));
    });
    drawn_under(&view, &[&view], usize::MAX, cx);
    let first = started.elapsed().as_secs_f64() * 1000.;
    let opened = footprint_mb();
    let (height, ratio) = view.update_in(cx, |view, window, _| {
        let height = pdf_of(view).canvas.as_ref().unwrap().layout.as_ref().unwrap().height;
        (height, window.scale_factor())
    });
    println!(
        "{}: laid out {laid_out:.0} ms, first view drawn {first:.0} ms, screen scale {ratio}; footprint {before:.0} MB before, \
         {opened:.0} MB once the first view drew",
        book.display()
    );
    let (mut y, mut steps, mut held_max, mut held_sum, mut foot_max) = (0., 0, 0usize, 0usize, opened);
    let scrolling = std::time::Instant::now();
    while y < height {
        scroll(&view, y, cx);
        drawn_under(&view, &[&view], usize::MAX, cx);
        let held = held_bytes(&[&view], cx);
        held_max = held_max.max(held);
        held_sum += held;
        steps += 1;
        if steps % 20 == 0 {
            foot_max = foot_max.max(footprint_mb());
        }
        y += 400.;
    }
    let text_bytes = view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        canvas
            .texts
            .values()
            .map(|page| {
                page.text.len()
                    + std::mem::size_of_val(page.ink.as_slice())
                    + page
                        .glyphs
                        .iter()
                        .map(|glyph| glyph.text.len() + std::mem::size_of_val(glyph))
                        .sum::<usize>()
            })
            .sum::<usize>()
    });
    println!("text kept at the end {:.3} MB", text_bytes as f64 / 1e6);
    println!(
        "scrolled {height:.0} pt in {steps} steps ({:.0} ms): page images held max {:.1} MB, mean {:.1} MB; footprint max \
         {foot_max:.0} MB, at the end {:.0} MB",
        scrolling.elapsed().as_secs_f64() * 1000.,
        held_max as f64 / 1e6,
        held_sum as f64 / steps.max(1) as f64 / 1e6,
        footprint_mb()
    );
}

/// Every page image the PDFs in `views` hold together, each once, in bytes: counted from their own state, apart from
/// the cap's account.
fn held_bytes(views: &[&gpui_kit::Entity<FileView>], cx: &mut gpui_kit::VisualTestContext) -> usize {
    let mut images: Vec<Arc<gpui_kit::RenderImage>> = Vec::new();
    for view in views {
        let held = view.update(cx, |view, _| {
            let pdf = pdf_of(view);
            let mut held = pdf.sheet_images();
            held.extend(pdf.painted.iter().cloned());
            if let Some(canvas) = pdf.canvas.as_ref() {
                held.extend(canvas.drawn_images());
                held.extend(canvas.retired.iter().cloned());
            }
            held
        });
        for image in held {
            if !images.iter().any(|kept| Arc::ptr_eq(kept, &image)) {
                images.push(image);
            }
        }
    }
    images.iter().map(|image| super::pdf_memory::bytes(image)).sum()
}

/// Draw `view` until every page in view has the drawing it asked for, checking after each frame that the PDFs in
/// `views` hold no more than `cap` together; the buckets the pages in view are drawn at.
fn drawn_under(
    view: &gpui_kit::Entity<FileView>,
    views: &[&gpui_kit::Entity<FileView>],
    cap: usize,
    cx: &mut gpui_kit::VisualTestContext,
) -> Vec<i32> {
    for _ in 0..400 {
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        let held = held_bytes(views, cx);
        assert!(held <= cap, "{held} bytes held, over a cap of {cap}");
        cx.run_until_parked();
        if let Some(buckets) = view.update(cx, |view, _| pdf_of(view).canvas.as_ref().unwrap().view_drawn()) {
            return buckets;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the pages in view never drew");
}

/// The bytes of one page's drawing at the zoom shown.
fn page_bytes(view: &gpui_kit::Entity<FileView>, cx: &mut gpui_kit::VisualTestContext) -> usize {
    view.update(cx, |view, _| {
        super::pdf_memory::bytes(&pdf_of(view).canvas.as_ref().unwrap().drawn_images()[0])
    })
}

fn scroll(view: &gpui_kit::Entity<FileView>, y: f32, cx: &mut gpui_kit::VisualTestContext) {
    view.update(cx, |view, _| pdf_of(view).canvas.as_ref().unwrap().scroll_to((0., y)));
}

fn text_book(dir: &TempDir, stream: &str) -> FileViewState {
    let bytes = super::super::pdf::tests::pdf_built(60, stream, "", "");
    std::fs::write(dir.path().join("book.pdf"), bytes).unwrap();
    FileViewState {
        path: "book.pdf".into(),
        ..Default::default()
    }
}

#[gpui_kit::test]
fn page_text_is_kept_only_near_the_view(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open_laid_out(
        &host,
        dir.path(),
        text_book(&dir, "BT /F1 12 Tf 72 720 Td (loss function) Tj ET"),
        cx,
    );
    first_page_read(&view, cx);
    let height = view.update(cx, |view, _| {
        pdf_of(view).canvas.as_ref().unwrap().layout.as_ref().unwrap().height
    });
    let mut y = 0.;
    while y < height {
        scroll(&view, y, cx);
        drawn_under(&view, &[&view], usize::MAX, cx);
        y += 400.;
    }
    view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        assert!(canvas.in_view.contains(&59));
        assert!(!canvas.texts.contains_key(&0));
        assert!(canvas.texts.len() <= super::pdf_canvas::TEXT_PAGES_KEPT + canvas.in_view.len());
    });
    scroll(&view, 0., cx);
    first_page_read(&view, cx);
}

#[gpui_kit::test]
fn copying_again_after_scrolling_reloads_evicted_selection_pages(cx: &mut TestAppContext) {
    use super::super::reader::Mark;

    init(cx);
    let dir = TempDir::new();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open_laid_out(
        &host,
        dir.path(),
        text_book(&dir, "BT /F1 12 Tf 72 400 Td (loss function) Tj ET"),
        cx,
    );
    first_page_read(&view, cx);
    let page_30 = view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_mut().unwrap();
        canvas.selection = Some((Mark { page: 0, glyph: 0 }, Mark { page: 16, glyph: 12 }));
        canvas.layout.as_ref().unwrap().pages[29][1]
    });
    let copy = |cx: &mut gpui_kit::VisualTestContext| {
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(String::new()));
        view.update_in(cx, |view, window, cx| {
            view.copy_selection(&super::CopyPdfText, window, cx)
        });
        for _ in 0..400 {
            view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
            cx.run_until_parked();
            if let Some(text) = cx
                .read_from_clipboard()
                .and_then(|item| item.text())
                .filter(|text| !text.is_empty())
            {
                return text;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the selection never copied");
    };
    let before = copy(cx);
    assert_eq!(before.matches("loss function").count(), 17);
    scroll(&view, page_30, cx);
    drawn_under(&view, &[&view], usize::MAX, cx);
    view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        assert!(canvas.in_view.contains(&29));
        assert!(canvas.texts.contains_key(&0));
        assert!(!canvas.texts.contains_key(&8));
    });
    scroll(&view, 0., cx);
    first_page_read(&view, cx);
    assert_eq!(copy(cx), before);
}

#[gpui_kit::test]
fn scrolling_a_long_book_holds_about_three_screens_of_pages(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("book.pdf"), super::super::pdf::tests::pdf(60)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let saved = FileViewState {
        path: "book.pdf".into(),
        ..Default::default()
    };
    let view = open_laid_out(&host, dir.path(), saved, cx);
    drawn_under(&view, &[&view], usize::MAX, cx);
    let page = page_bytes(&view, cx);
    let (height, screen) = view.update_in(cx, |view, window, _| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        let (width, height) = canvas.view_size(640.);
        let screen = (width * height * window.scale_factor().powi(2) * 4.) as usize;
        (canvas.layout.as_ref().unwrap().height, screen)
    });
    let limit = 3 * screen.max(page) + page;
    let mut y = 0.;
    while y < height {
        scroll(&view, y, cx);
        drawn_under(&view, &[&view], limit, cx);
        y += 400.;
    }
    view.update(cx, |view, _| {
        assert!(pdf_of(view).canvas.as_ref().unwrap().in_view.contains(&59));
    });
}

#[gpui_kit::test]
fn the_reader_never_holds_more_than_the_cap_while_scrolling_a_long_book(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("book.pdf"), super::super::pdf::tests::pdf(60)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let saved = FileViewState {
        path: "book.pdf".into(),
        ..Default::default()
    };
    let view = open_laid_out(&host, dir.path(), saved, cx);
    drawn_under(&view, &[&view], usize::MAX, cx);
    // The cap: five pages, which the book passes many times over.
    let page = page_bytes(&view, cx);
    let cap = 5 * page;
    cx.update(|_, cx| super::pdf_memory::set_cap(cap, cx));
    let (freed_before, mut seen) = (freed(), Vec::<std::sync::Weak<gpui_kit::RenderImage>>::new());
    let height = view.update(cx, |view, _| {
        pdf_of(view).canvas.as_ref().unwrap().layout.as_ref().unwrap().height
    });
    let mut y = 0.;
    while y < height {
        scroll(&view, y, cx);
        drawn_under(&view, &[&view], cap, cx);
        for image in view.update(cx, |view, _| pdf_of(view).canvas.as_ref().unwrap().drawn_images()) {
            if !seen.iter().any(|old| std::ptr::eq(old.as_ptr(), Arc::as_ptr(&image))) {
                seen.push(Arc::downgrade(&image));
            }
        }
        y += 400.;
    }
    let drawn = seen.len();
    assert!(drawn >= 60, "every page drew: {drawn}");
    assert!(live(&seen) * page <= cap, "{} drawings still held", live(&seen));
    assert!(
        freed() - freed_before >= drawn - cap / page,
        "each drawing let go left the GPU: {} of {drawn}",
        freed() - freed_before
    );
}

#[gpui_kit::test]
fn pages_in_view_that_alone_pass_the_cap_draw_smaller_and_sharp_again_once_they_fit(cx: &mut TestAppContext) {
    use super::super::pdf_layout::Zoom;
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("pages.pdf"), super::super::pdf::tests::pdf(6)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let saved = FileViewState {
        path: "pages.pdf".into(),
        ..Default::default()
    };
    let view = open_laid_out(&host, dir.path(), saved, cx);
    let fitted = drawn_under(&view, &[&view], usize::MAX, cx);
    // The cap: just short of one page at 300%, room for two fitted.
    let asked = view.update_in(cx, |_, window, _| {
        super::super::pdf_engine::capped_bucket((612., 792.), 3. * window.scale_factor())
    });
    let cap = super::pdf_memory::page_bytes((612., 792.), asked) - 1;
    assert!(cap >= 2 * page_bytes(&view, cx));
    cx.update(|_, cx| super::pdf_memory::set_cap(cap, cx));
    view.update(cx, |view, cx| view.zoom_canvas(Zoom::Scale(3.), None, cx));
    let zoomed = drawn_under(&view, &[&view], cap, cx);
    assert!(
        zoomed.iter().all(|bucket| *bucket < asked),
        "drawn at {zoomed:?}, smaller than {asked}"
    );
    view.update(cx, |view, cx| view.zoom_canvas(Zoom::FitWidth, None, cx));
    let again = drawn_under(&view, &[&view], cap, cx);
    assert!(
        again.iter().all(|bucket| *bucket == fitted[0]),
        "{again:?} against {fitted:?}"
    );
}

/// Open a six page PDF and zoom it to `asked` pixels a point on this window's screen (`None`: Fit width); the view and
/// the pixel ratio.
fn open_zoomed(
    dir: &TempDir,
    asked: Option<f32>,
    host: &gpui_kit::Entity<Host>,
    cx: &mut gpui_kit::VisualTestContext,
) -> (gpui_kit::Entity<FileView>, f32) {
    use super::super::pdf_layout::Zoom;
    let saved = FileViewState {
        path: "pages.pdf".into(),
        ..Default::default()
    };
    let view = open_laid_out(host, dir.path(), saved, cx);
    let ratio = view.update_in(cx, |_, window, _| window.scale_factor());
    if let Some(asked) = asked {
        view.update(cx, |view, cx| view.zoom_canvas(Zoom::Scale(asked / ratio), None, cx));
    }
    (view, ratio)
}

/// Draw `view` until the tiles it asks for have all come (and at least one is asked for), checking after each frame
/// that it holds no more than `cap`.
fn tiles_drawn(view: &gpui_kit::Entity<FileView>, cap: usize, cx: &mut gpui_kit::VisualTestContext) {
    for _ in 0..600 {
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        let held = held_bytes(&[view], cx);
        assert!(held <= cap, "{held} bytes held, over a cap of {cap}");
        cx.run_until_parked();
        let done = view.update(cx, |view, _| {
            let tiles = &pdf_of(view).canvas.as_ref().unwrap().tiles;
            let drawn = tiles.drawn_keys();
            let wanted = tiles.wanted_keys();
            !wanted.is_empty() && wanted.iter().all(|key| drawn.contains(key))
        });
        if done {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let state = view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        format!(
            "wanted {:?}, drawn {:?}, pages {:?}, in view {:?}, scrolled {:?}, held {}",
            canvas.tiles.wanted_keys(),
            canvas.tiles.drawn_keys(),
            canvas.drawn_keys(),
            canvas.in_view,
            canvas.scrolled(),
            canvas.drawn_images().len()
        )
    });
    panic!("the tiles never drew: {state}");
}

fn tile_keys(
    view: &gpui_kit::Entity<FileView>,
    cx: &mut gpui_kit::VisualTestContext,
) -> Vec<super::super::pdf_engine::TileKey> {
    view.update(cx, |view, _| pdf_of(view).canvas.as_ref().unwrap().tiles.drawn_keys())
}

#[gpui_kit::test]
fn ordinary_zoom_asks_for_no_tiles(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("pages.pdf"), super::super::pdf::tests::pdf(6)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    // Fit width, then 4 px a point: a Letter page is 7.8 MP, the last size it draws whole.
    for asked in [None, Some(4.)] {
        let (view, _) = open_zoomed(&dir, asked, &host, cx);
        drawn_under(&view, &[&view], usize::MAX, cx);
        for _ in 0..5 {
            view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
            cx.run_until_parked();
        }
        view.update(cx, |view, _| {
            let canvas = pdf_of(view).canvas.as_ref().unwrap();
            assert!(canvas.tiles.wanted_keys().is_empty() && canvas.tiles.drawn_keys().is_empty());
            assert!(canvas.tiles.shown.is_empty());
        });
    }
}

#[gpui_kit::test]
fn above_the_cap_tiles_at_the_true_zoom_cover_the_view_over_the_capped_page(cx: &mut TestAppContext) {
    use super::super::pdf_engine::{TILE, bucket, bucket_scale, capped_bucket};
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("pages.pdf"), super::super::pdf::tests::pdf(6)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    // 6 px a point: 17 MP for a page whole, past the 8 MP cap.
    let (view, _) = open_zoomed(&dir, Some(6.), &host, cx);
    drawn_under(&view, &[&view], usize::MAX, cx);
    tiles_drawn(&view, usize::MAX, cx);
    view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        let tiles = canvas.tiles.drawn_keys();
        let true_bucket = bucket(6.);
        assert!(tiles.iter().all(|key| key.bucket == true_bucket), "{tiles:?}");
        let capped = capped_bucket((612., 792.), 6.);
        assert!(capped < true_bucket, "the page itself draws capped");
        assert!(canvas.drawn_keys().iter().all(|key| key.bucket <= capped));
        // Under the tiles, every page in view still shows its capped drawing: never blank.
        assert!(
            canvas
                .shown
                .iter()
                .filter(|(page, ..)| canvas.in_view.contains(page))
                .all(|(.., image)| image.is_some())
        );
        // Every point of the view on a page in view lies in exactly one tile.
        let layout = canvas.layout.as_ref().unwrap();
        let (scroll_x, scroll_y) = canvas.scrolled();
        let size = canvas.view_size(640.);
        let mut covered = 0;
        for page in canvas.in_view.clone() {
            let [left, top, right, bottom] = layout.pages[page];
            let (x0, x1) = (left.max(scroll_x), right.min(scroll_x + size.0));
            let (y0, y1) = (top.max(scroll_y), bottom.min(scroll_y + size.1));
            let mut y = y0 + 0.5;
            while y < y1 {
                let mut x = x0 + 0.5;
                while x < x1 {
                    let inside = canvas
                        .tiles
                        .shown
                        .iter()
                        .filter(|tile| tile.rect[0] <= x && x < tile.rect[2] && tile.rect[1] <= y && y < tile.rect[3])
                        .count();
                    assert_eq!(inside, 1, "page {page} at ({x}, {y})");
                    covered += 1;
                    x += 23.;
                }
                y += 29.;
            }
        }
        assert!(covered > 100, "{covered} points checked");
        // A tile is 1024 px square at the true scale, less at the page's edge.
        let image = &canvas.tiles.images()[0];
        let drawn = image.size(0);
        assert!(drawn.width.0 <= TILE as i32 && drawn.height.0 <= TILE as i32);
        assert!(bucket_scale(true_bucket) >= 6.);
    });
}

#[gpui_kit::test]
fn tiles_are_held_under_the_cap_and_let_go_once_they_scroll_away(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("pages.pdf"), super::super::pdf::tests::pdf(6)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _) = open_zoomed(&dir, Some(6.), &host, cx);
    // The cap: the one page in view, as drawn, and room for six tiles, which the view alone passes. (A page is as tall
    // as the view at this zoom, so one page is in view and the rest are far.)
    let capped = super::super::pdf_engine::capped_bucket((612., 792.), 6.);
    let page = super::pdf_memory::page_bytes((612., 792.), capped);
    let cap = page + 6 * 4 * 1024 * 1024;
    cx.update(|_, cx| super::pdf_memory::set_cap(cap, cx));
    drawn_under(&view, &[&view], cap, cx);
    tiles_drawn(&view, cap, cx);
    let first = tile_keys(&view, cx);
    assert!(!first.is_empty() && first.iter().all(|key| key.page == 0), "{first:?}");
    assert!(first.len() <= 6, "the cap holds at most six: {}", first.len());
    // Scrolled four pages down: the first page's tiles go, freed from the GPU, and the page there gets its own.
    let (before, mut seen) = (freed(), Vec::<std::sync::Weak<gpui_kit::RenderImage>>::new());
    view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        seen.extend(canvas.tiles.images().iter().map(Arc::downgrade));
        let top = canvas.layout.as_ref().unwrap().pages[4][1];
        // Within the page, so no other page is in view.
        canvas.scroll_to((0., top + 20.));
    });
    tiles_drawn(&view, cap, cx);
    let after = tile_keys(&view, cx);
    assert!(!after.is_empty() && after.iter().all(|key| key.page >= 3), "{after:?}");
    // The next frame frees what the last let go.
    view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
    assert_eq!(live(&seen), 0, "the first page's tiles are no longer held");
    assert!(
        freed() - before >= first.len(),
        "each left the GPU: {}",
        freed() - before
    );
    assert!(held_bytes(&[&view], cx) <= cap);
    // Zoomed back out below the cap: every tile goes.
    view.update(cx, |view, cx| {
        view.zoom_canvas(super::super::pdf_layout::Zoom::FitWidth, None, cx)
    });
    cx.update(|_, cx| super::pdf_memory::set_cap(usize::MAX, cx));
    drawn_under(&view, &[&view], usize::MAX, cx);
    assert!(tile_keys(&view, cx).is_empty());
}

#[gpui_kit::test]
fn a_page_theme_change_lets_the_tiles_of_the_other_go_and_draws_them_again(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.path().join("pages.pdf"), super::super::pdf::tests::pdf(6)).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _) = open_zoomed(&dir, Some(6.), &host, cx);
    tiles_drawn(&view, usize::MAX, cx);
    view.update(cx, |view, cx| view.set_page_theme(Theme::Dark, cx));
    tiles_drawn(&view, usize::MAX, cx);
    let keys = tile_keys(&view, cx);
    assert!(
        !keys.is_empty() && keys.iter().all(|key| key.theme == Theme::Dark),
        "{keys:?}"
    );
}

#[gpui_kit::test]
fn a_pdf_in_a_tab_behind_gives_up_its_pages_when_the_one_read_needs_the_room(cx: &mut TestAppContext) {
    init(cx);
    let dir = TempDir::new();
    for name in ["first.pdf", "second.pdf"] {
        std::fs::write(dir.path().join(name), super::super::pdf::tests::pdf(30)).unwrap();
    }
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let saved = |path: &str| FileViewState {
        path: path.into(),
        ..Default::default()
    };
    let first = open_laid_out(&host, dir.path(), saved("first.pdf"), cx);
    drawn_under(&first, &[&first], usize::MAX, cx);
    let page = page_bytes(&first, cx);
    let cap = 6 * page;
    cx.update(|_, cx| super::pdf_memory::set_cap(cap, cx));
    // The first is read some way: it keeps the pages it scrolled past, as far as the cap lets it.
    for y in [800., 1600., 2400., 3200.] {
        scroll(&first, y, cx);
        drawn_under(&first, &[&first], cap, cx);
    }
    let first_held = held_bytes(&[&first], cx);
    assert!(first_held >= cap / 2, "{first_held} of {cap}");
    // Its tab goes behind the second's, and it paints no more.
    cx.executor().advance_clock(std::time::Duration::from_secs(3));
    let second = open_laid_out(&host, dir.path(), saved("second.pdf"), cx);
    for y in [0., 800., 1600.] {
        scroll(&second, y, cx);
        drawn_under(&second, &[&first, &second], cap, cx);
    }
    // The one read draws the pages around its view as well, in the room the other gave up.
    all_shown_drawn(&second, cx);
    assert!(held_bytes(&[&first, &second], cx) <= cap);
    let first_after = held_bytes(&[&first], cx);
    assert!(
        first_after < first_held,
        "the PDF behind gave up its pages: {first_after} of {first_held}"
    );
}

#[gpui_kit::test]
fn copy_and_copy_with_citation_give_the_selected_blocks(cx: &mut TestAppContext) {
    use crate::pdf_blocks::tests::{PARA, at, margin_page};
    use crate::reader::Mark;
    init(cx);
    let dir = TempDir::new();
    std::fs::write(
        dir.path().join("passage.pdf"),
        crate::pdf::tests::pdf_pages(&[&margin_page()]),
    )
    .unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let saved = FileViewState {
        path: "passage.pdf".into(),
        ..Default::default()
    };
    let view = open_laid_out(&host, dir.path(), saved, cx);
    first_page_read(&view, cx);
    view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_mut().unwrap();
        let g = &canvas.texts[&0].glyphs;
        canvas.selection = Some((
            Mark {
                page: 0,
                glyph: at(g, "Alpha"),
            },
            Mark {
                page: 0,
                glyph: at(g, PARA[3]) + PARA[3].len() - 1,
            },
        ));
        for cite in [false, true] {
            let copied = canvas.copy(cite).unwrap();
            assert_eq!(copied.text, PARA.join(" "));
            assert_eq!(copied.cite, cite);
        }
    });
}
