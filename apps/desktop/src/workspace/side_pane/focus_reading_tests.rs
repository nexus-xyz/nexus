//! Headless: focus reading on a PDF in the Workbench's Files hides the sidebar, the Workbench's tabs and the Files
//! header, and puts back exactly what it found when it ends, without saving the sidebar's hiding. Escape leaves it once
//! nothing in the PDF takes the key, and leaving the PDF ends it.
use super::*;
use crate::side::file_view::{FOCUS_READING_KEYS, ToggleFocusReading};
use crate::workspace::machine_source::MachineSource;
use core::prelude::v1::test;
use gpui_kit::{TestAppContext, VisualTestContext};

const ID: &str = "focus-reading";

/// A PDF of one Letter page with a line of text, with a correct cross-reference table.
fn pdf() -> Vec<u8> {
    let stream = "BT /F1 24 Tf 72 700 Td (Deep learning) Tj ET";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
         /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>"
            .to_string(),
        format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (n, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{object}\nendobj\n", n + 1).bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for offset in offsets {
        out.extend(format!("{offset:010} 00000 n \n").bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .bytes(),
    );
    out
}

/// A Code session with the sidebar open and its Workbench docked on Files, `book.pdf` and `notes.txt` in its folder,
/// the PDF open and drawn.
fn reading<'a>(
    cx: &'a mut TestAppContext,
    folder: &std::path::Path,
) -> (Entity<Workspace>, Entity<Files>, &'a mut VisualTestContext) {
    std::fs::write(folder.join("book.pdf"), pdf()).expect("write the book");
    std::fs::write(folder.join("notes.txt"), "notes").expect("write the notes");
    cx.update(gpui_kit::init);
    cx.update(|cx| cx.bind_keys(crate::key_bindings()));
    let (gateway, _) = crate::gateway::Gateway::start();
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    let place = crate::side::Place::Here(Ok(crate::code::SessionFolder {
        path: folder.into(),
        base: None,
    }
    .into()));
    let mut made = None;
    let (workspace, cx) = cx.add_window_view(|window, cx| {
        let mut workspace = Workspace::with_machine_source(
            std::sync::Arc::new(gateway),
            events,
            arrivals,
            false,
            MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = Task::ready(());
        workspace.code = None;
        workspace.runner = None;
        workspace.auth = crate::workspace::Auth::SignedIn;
        let mut view = crate::workspace::code_view::new_code_view(ID.into(), window, cx);
        view.loaded = true;
        workspace.view = View::Code(view);
        workspace.side.fixture_session(ID);
        workspace.sidebar.open = true;
        workspace.side.open = true;
        workspace.side.maximized = false;
        workspace.side.select_tool(Tool::Files);
        let files = cx.new(|cx| Files::new(place, window, cx));
        files.update(cx, |files, cx| files.open_at("book.pdf".into(), None, window, cx));
        workspace.side.files = Some(files.clone());
        made = Some(files);
        workspace
    });
    let files = made.expect("Files is made with the window");
    workspace.update_in(cx, |_, window, _| window.activate_window());
    drawn(cx);
    (workspace, files, cx)
}

/// Draw until the PDF has read, its render thread has opened and its page is laid out.
fn drawn(cx: &mut VisualTestContext) {
    for _ in 0..400 {
        draw(cx);
        if cx.debug_bounds("file-pdf-text").is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the PDF never drew");
}

/// Focus reading's action, from the PDF's page with the keys, as its keys, its View menu row and its Exit button send
/// it.
fn toggle(files: &Entity<Files>, cx: &mut VisualTestContext) {
    files.update_in(cx, |files, window, cx| files.focus_pdf(window, cx));
    cx.dispatch_action(ToggleFocusReading);
    draw(cx);
}

/// Draw, and draw again once the sidebar's and the Workbench's motion has settled.
fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.executor().advance_clock(crate::motion::PANEL * 2);
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn layout(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (bool, bool, bool) {
    workspace.read_with(cx, |workspace, _| {
        (
            workspace.focus_reading(),
            workspace.sidebar.open,
            workspace.side.maximized,
        )
    })
}

/// The chrome focus reading hides: the Files header, and the Workbench's head with its tabs, Expand and Close.
fn chrome_shown(cx: &mut VisualTestContext) -> bool {
    let header = cx.debug_bounds("file-header").is_some();
    let head = cx.debug_bounds("side-close").is_some();
    assert_eq!(header, head, "the header and the Workbench's head come and go together");
    head
}

#[gpui_kit::test]
fn focus_reading_puts_back_the_sidebar_and_the_workbench_from_every_layout_without_saving_the_sidebar(
    cx: &mut TestAppContext,
) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let _settings = crate::paths::IsolatedAppSettings::new();
    let folder = tempfile::tempdir().expect("a session folder");
    let (workspace, files, cx) = reading(cx, folder.path());
    for sidebar_open in [true, false] {
        for maximized in [true, false] {
            crate::paths::save_sidebar_open(sidebar_open);
            workspace.update(cx, |workspace, cx| {
                workspace.sidebar.open = sidebar_open;
                workspace.side.maximized = maximized;
                cx.notify();
            });
            draw(cx);
            let found = (false, sidebar_open, maximized);
            assert_eq!(layout(&workspace, cx), found);
            assert!(chrome_shown(cx), "{found:?}");
            assert!(cx.debug_bounds("pdf-exit-focus").is_none());

            toggle(&files, cx);
            assert_eq!(layout(&workspace, cx), (true, false, true), "from {found:?}");
            assert!(!chrome_shown(cx), "from {found:?}");
            assert!(cx.debug_bounds("pdf-toolbar").is_some(), "the PDF's toolbar stays");
            let exit = cx.debug_bounds("pdf-exit-focus").expect("the toolbar ends with Exit");
            let toolbar = cx.debug_bounds("pdf-toolbar").unwrap();
            assert!(exit.right() <= toolbar.right() && exit.top() >= toolbar.top());
            assert_eq!(
                crate::paths::sidebar_open(),
                Some(sidebar_open),
                "the hidden sidebar is not saved"
            );

            toggle(&files, cx);
            assert_eq!(layout(&workspace, cx), found);
            assert!(chrome_shown(cx), "back from {found:?}");
            assert!(cx.debug_bounds("pdf-exit-focus").is_none());
            assert_eq!(crate::paths::sidebar_open(), Some(sidebar_open));
        }
    }
}

#[gpui_kit::test]
fn escape_closes_the_pdfs_find_bar_before_it_leaves_focus_reading(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let _settings = crate::paths::IsolatedAppSettings::new();
    let folder = tempfile::tempdir().expect("a session folder");
    let (workspace, files, cx) = reading(cx, folder.path());
    files.update_in(cx, |files, window, cx| files.focus_pdf(window, cx));
    cx.simulate_keystrokes(FOCUS_READING_KEYS);
    draw(cx);
    assert_eq!(
        layout(&workspace, cx),
        (true, false, true),
        "the page's keys turn it on"
    );
    cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-f" } else { "ctrl-f" });
    draw(cx);
    assert!(
        cx.debug_bounds("pdf-find").is_some(),
        "⌘F opens the find bar in focus reading"
    );
    assert_eq!(layout(&workspace, cx), (true, false, true), "find keeps focus reading");
    // The first Escape is the find bar's: it closes, and focus reading stays. Had it done nothing, the next one would
    // find the bar still open and do nothing again.
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(workspace.read_with(cx, |workspace, _| workspace.focus_reading()));
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert_eq!(layout(&workspace, cx), (false, true, false), "the next one leaves");
    assert!(chrome_shown(cx));
    // In a maximized Workbench, too, the find bar's Escape comes before the one that puts the Workbench back.
    workspace.update(cx, |workspace, cx| {
        workspace.side.maximized = true;
        cx.notify();
    });
    draw(cx);
    files.update_in(cx, |files, window, cx| files.focus_pdf(window, cx));
    cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-f" } else { "ctrl-f" });
    draw(cx);
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert_eq!(
        layout(&workspace, cx),
        (false, true, true),
        "find closed, the Workbench stays"
    );
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert_eq!(layout(&workspace, cx), (false, true, false), "then it goes back");
}

#[gpui_kit::test]
fn escape_in_the_page_field_closes_only_the_field_and_a_second_one_leaves_focus_reading(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let _settings = crate::paths::IsolatedAppSettings::new();
    let folder = tempfile::tempdir().expect("a session folder");
    let (workspace, files, cx) = reading(cx, folder.path());
    files.update_in(cx, |files, window, cx| files.focus_pdf(window, cx));
    cx.simulate_keystrokes(FOCUS_READING_KEYS);
    draw(cx);
    assert_eq!(layout(&workspace, cx), (true, false, true));
    // Pressing the page number turns it into the go-to-page field.
    let number = cx.debug_bounds("pdf-page-number").expect("the page number");
    cx.simulate_click(number.center(), Default::default());
    draw(cx);
    assert!(
        cx.debug_bounds("pdf-page-number").is_none(),
        "the field replaced the label"
    );
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(
        cx.debug_bounds("pdf-page-number").is_some(),
        "the first Escape closed the field"
    );
    assert_eq!(layout(&workspace, cx), (true, false, true), "focus reading stays on");
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert_eq!(layout(&workspace, cx), (false, true, false), "the second one leaves");
}

#[gpui_kit::test]
fn leaving_the_pdf_or_the_workbench_ends_focus_reading_and_puts_the_window_back(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let _settings = crate::paths::IsolatedAppSettings::new();
    let folder = tempfile::tempdir().expect("a session folder");
    let (workspace, files, cx) = reading(cx, folder.path());
    toggle(&files, cx);
    assert_eq!(layout(&workspace, cx), (true, false, true));
    // Another file: focus reading ends, the window as it was.
    files.update_in(cx, |files, window, cx| {
        files.open_at("notes.txt".into(), None, window, cx)
    });
    draw(cx);
    assert_eq!(layout(&workspace, cx), (false, true, false));
    assert!(chrome_shown(cx));
    // A file that is not a PDF offers no focus reading.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.on_toggle_focus_reading(&ToggleFocusReading, window, cx)
    });
    draw(cx);
    assert!(!workspace.read_with(cx, |workspace, _| workspace.focus_reading()));
    // Back on the PDF, hiding the Workbench ends it too.
    files.update_in(cx, |files, window, cx| {
        files.open_at("book.pdf".into(), None, window, cx)
    });
    drawn(cx);
    toggle(&files, cx);
    assert_eq!(layout(&workspace, cx), (true, false, true));
    workspace.update_in(cx, |workspace, window, cx| workspace.toggle_side_pane(window, cx));
    draw(cx);
    workspace.read_with(cx, |workspace, _| {
        assert!(!workspace.focus_reading() && !workspace.side.open);
        assert!(workspace.sidebar.open, "the sidebar returns");
    });
}
