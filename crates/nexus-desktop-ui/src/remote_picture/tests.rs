use super::*;
use core::prelude::v1::test;
use gpui_kit::component::text::TextViewState;
use gpui_kit::http_client::{FakeHttpClient, Response};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A 1x1 PNG.
const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

struct Answer(Entity<TextViewState>);

impl Render for Answer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(external_link::text_view(&self.0).selectable(true))
    }
}

/// Draws `markdown` as an answer until nothing changes. Returns the requests it made.
fn draw<'a>(cx: &'a mut TestAppContext, markdown: &str) -> (Arc<AtomicUsize>, &'a mut VisualTestContext) {
    let requests = Arc::new(AtomicUsize::new(0));
    let sent = requests.clone();
    let http = FakeHttpClient::create(move |_| {
        sent.fetch_add(1, Ordering::Relaxed);
        async { Ok(Response::builder().status(404).body(Default::default()).unwrap()) }
    });
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_http_client(http);
    });
    let (_, cx) = cx.add_window_view(|_, cx| Answer(cx.new(|cx| TextViewState::markdown(markdown, cx))));
    for _ in 0..3 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }
    (requests, cx)
}

#[gpui_kit::test]
fn an_answer_with_remote_pictures_makes_no_request(cx: &mut TestAppContext) {
    let (requests, _) = draw(
        cx,
        "Here: ![plan](https://example.invalid/a.png?d=secret) and ![other][one]\n\n\
         [one]: https://example.invalid/b.png\n\n\
         In a line <img src=\"https://example.invalid/c.png\"> of text\n\n\
         <p align=\"center\"><img alt=\"d\" src='https://example.invalid/d.png'></p>\n\n\
         [![badge](https://example.invalid/e.png)](https://example.com)\n\n\
         - ![](http://example.invalid/f.png)\n\n\
         | a |\n|---|\n| ![](https://example.invalid/g.png) |\n\n\
         ![](//example.invalid/h.png) ![](file://server/share/i.png) ![](\\\\server\\share\\j.png)",
    );
    assert_eq!(requests.load(Ordering::Relaxed), 0);
}

#[gpui_kit::test]
fn a_press_opens_the_picture_in_the_browser(cx: &mut TestAppContext) {
    let (requests, cx) = draw(cx, "![plan](https://example.invalid/a.png?d=1)");
    let link = cx.debug_bounds("remote-picture").expect("the picture's link");
    cx.simulate_click(link.center(), Modifiers::none());
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.invalid/a.png?d=1"));
    assert_eq!(requests.load(Ordering::Relaxed), 0);
}

#[gpui_kit::test]
fn a_press_on_a_picture_in_a_link_opens_that_link(cx: &mut TestAppContext) {
    let (_, cx) = draw(
        cx,
        "[![badge](https://example.invalid/a.png)](https://example.com/build)",
    );
    cx.simulate_click(point(px(5.), px(8.)), Modifiers::none());
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/build"));
}

/// The HTML form draws a view of its own: its link opens too.
#[gpui_kit::test]
fn a_press_opens_a_picture_written_as_a_block_of_html(cx: &mut TestAppContext) {
    let (requests, cx) = draw(cx, "<p><img src=\"https://example.invalid/a.png\" alt=\"plan\"></p>");
    cx.simulate_click(point(px(5.), px(8.)), Modifiers::none());
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.invalid/a.png"));
    assert_eq!(requests.load(Ordering::Relaxed), 0);
}

#[test]
fn only_a_picture_in_the_text_itself_draws() {
    let image = |uri: &str| matches!(source(&SharedUri::from(uri.to_string())), ImageSource::Image(_));
    assert!(image(PNG));
    assert!(image(
        "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg'/%3E"
    ));
    for uri in [
        "https://example.invalid/a.png",
        "file:///etc/a.png",
        "\\\\server\\share\\a.png",
        "a.png",
        "é",
        "",
    ] {
        assert!(!image(uri), "{uri}");
    }
}

#[test]
fn the_link_names_the_host_the_address_has() {
    let label = |address: &str, alt: &str| Picture::new(address, alt).map(|picture| picture.label());
    assert_eq!(
        label("https://example.invalid/a.png", "").as_deref(),
        Some("Picture from example.invalid")
    );
    assert_eq!(
        label("https://nexus.xyz@example.invalid/a.png", " {host}\nplan \u{202e}").as_deref(),
        Some("{host} plan (picture from example.invalid)")
    );
    let long = format!("https://nexus.xyz.{}.example.invalid/", "a".repeat(60));
    let label = label(&long, "").unwrap();
    assert!(
        !label.contains("nexus.xyz") && label.ends_with("example.invalid"),
        "{label}"
    );
    assert_eq!(Picture::new("file://server/share/a.png", ""), None);
}

#[test]
fn html_keeps_everything_but_its_remote_pictures() {
    assert_eq!(
        with_links("<p>Hi <IMG width=3 src=https://example.invalid/a.png?b=1&amp;c=2 /> there</p>").as_deref(),
        Some("<p>Hi <a href=\"https://example.invalid/a.png?b=1&amp;c=2\">Picture from example.invalid</a> there</p>")
    );
    assert_eq!(
        with_links("<a href=\"https://example.com\"><img alt=\"<b>\" src=\"https://example.invalid/a.png\"></a>")
            .as_deref(),
        Some("<a href=\"https://example.com\">&lt;b&gt; (picture from example.invalid)</a>")
    );
    for html in [
        "<p>text < 3</p>",
        "<img src=\"a.png\">",
        "<img",
        "<img src=\"https://x",
        "<image src='https://x/'>",
    ] {
        assert_eq!(with_links(html), None, "{html}");
    }
}

/// usvg reads the file an SVG names. On Windows a network path there reaches another computer.
#[gpui_kit::test]
fn an_svg_reads_no_file_it_names(cx: &mut TestAppContext) {
    let file = std::env::temp_dir().join(format!("nexus-svg-names-{}.png", std::process::id()));
    std::fs::write(&file, decode(PNG).unwrap().bytes()).unwrap();
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"4\"><image width=\"4\" height=\"4\" href=\"{}\"/></svg>",
        file.display()
    );
    let drawn = cx.update(|cx| cx.svg_renderer().render_single_frame(svg.as_bytes(), 1.).unwrap());
    std::fs::remove_file(&file).unwrap();
    assert!(drawn.as_bytes(0).unwrap().iter().all(|byte| *byte == 0));
}
