use super::*;
use core::prelude::v1::test;
use nexus_pull_requests::{pull_request, summary::Summary, watch::PullWatch};

#[test]
fn says_when_the_watch_last_read_the_pull_request() {
    let now = 1_800_000_000_000;
    assert_eq!(checked(now - 10_000, now), "Checked just now");
    assert_eq!(checked(now - 5 * 60_000, now), "Checked 5m ago");
    assert_eq!(checked(now - 3 * 3_600_000, now), "Checked 3h ago");
    assert!(checked(now - 30 * 86_400_000, now).starts_with("Checked on "));
}

#[test]
fn a_conflict_warns_and_a_pending_review_waits() {
    assert_eq!(note_icon("Conflicts with its base branch"), Lucide::TriangleAlert);
    assert_eq!(note_icon("Waiting for a review"), Lucide::Clock);
    assert_eq!(
        open_label(nexus_workbench::source_host::Host::GitLab),
        "Open merge request"
    );
}

#[gpui_kit::test]
fn the_open_action_is_a_button_apart_from_the_status_lines(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let pull = pull_request::parse(serde_json::json!({
        "number": 1274, "title": "fix(desktop): a new project no longer takes the folders that share its repositories",
        "url": "https://github.com/example/repo/pull/1274", "state": "OPEN", "isDraft": false,
        "mergeable": "MERGEABLE", "reviewDecision": "REVIEW_REQUIRED", "latestReviews": [],
        "statusCheckRollup": [{"name": "tests", "status": "COMPLETED", "conclusion": "SUCCESS"}]
    }))
    .unwrap();
    let summary = Summary::of(&pull);
    assert_eq!(summary.notes, ["Waiting for a review"]);
    let (_, cx) = cx.add_window_view(|_, _| {
        Preview::new(
            PullWatch {
                status: Some(pull),
                read_at: Some(code::now_ms()),
                ..PullWatch::default()
            },
            summary,
        )
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let status = cx.debug_bounds("session-peek-pull-status").expect("status lines");
    let footer = cx.debug_bounds("session-peek-pull-footer").expect("footer");
    let button = cx.debug_bounds("session-peek-open-pull").expect("open button");
    // The kit's control height, not a 18px text line like the status above it.
    assert_eq!(button.size.height, px(crate::pages::ui::CONTROL_HEIGHT));
    assert!(
        button.top() >= status.bottom(),
        "the action sits under the status lines"
    );
    assert!(
        button.right() <= footer.right() && button.left() > footer.left(),
        "it sits at the footer's end"
    );
}

#[gpui_kit::test]
fn the_card_lists_every_pull_request_with_the_open_ones_first(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let pull = |number: u64, state: &str| {
        pull_request::parse(serde_json::json!({
            "number": number, "title": format!("Change {number}"), "state": state, "isDraft": false,
            "url": format!("https://github.com/example/repo/pull/{number}"), "mergeable": "MERGEABLE",
            "headRefName": format!("branch-{number}"), "baseRefName": "main"
        }))
        .unwrap()
    };
    // The newest merged, two older still open: the watch's order, newest first.
    let pulls = vec![pull(30, "MERGED"), pull(20, "OPEN"), pull(10, "OPEN")];
    let summary = Summary::of(&pulls[1]);
    let (_, cx) = cx.add_window_view(|_, _| {
        Preview::new(
            PullWatch {
                status: Some(pulls[1].clone()),
                pulls,
                ..PullWatch::default()
            },
            summary,
        )
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let merged = cx.debug_bounds("pull-list-row-30").expect("a row for #30");
    for open in ["pull-list-row-20", "pull-list-row-10"] {
        let row = cx.debug_bounds(open).expect(open);
        assert!(row.top() < merged.top(), "{open} is open: it sits above the merged one");
    }
}

struct Children(Vec<crate::workspace::pull_rollup::ChildPulls>, Palette);

impl Render for Children {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(360.)).child(children(&self.0, self.1))
    }
}

#[gpui_kit::test]
fn a_parent_lists_its_subsessions_pull_requests_under_their_titles(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let pull = |number: u64, state: &str| {
        pull_request::parse(serde_json::json!({
            "number": number, "title": format!("Change {number}"), "state": state, "isDraft": false,
            "url": format!("https://github.com/example/repo/pull/{number}"), "mergeable": "MERGEABLE"
        }))
        .unwrap()
    };
    let kid = |id: &str, pulls| crate::workspace::pull_rollup::ChildPulls {
        id: id.into(),
        title: format!("Subsession {id}"),
        pulls,
    };
    // The merged one listed first; the open one comes first in the card.
    let kids = vec![kid("done", vec![pull(1, "MERGED")]), kid("busy", vec![pull(2, "OPEN")])];
    let palette = Palette::for_choice(crate::palette::ThemeChoice::Dark, WindowAppearance::Dark);
    let (_, cx) = cx.add_window_view(|_, _| Children(kids, palette));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let busy = cx
        .debug_bounds("session-peek-subsession-busy")
        .expect("the open subsession");
    let done = cx
        .debug_bounds("session-peek-subsession-done")
        .expect("the merged subsession");
    assert!(
        busy.top() < done.top(),
        "the subsession with an open pull request comes first"
    );
    for row in ["pull-list-row-1", "pull-list-row-2"] {
        assert!(cx.debug_bounds(row).is_some(), "{row} is listed");
    }
}

/// The card as the sidebar draws it for a session with `watch`: its title in the head, the pull request in the body and
/// its action in the foot.
struct Preview {
    watch: PullWatch,
    summary: Summary,
    palette: Palette,
    scroll: ScrollHandle,
    reduce_motion: bool,
}

impl Preview {
    fn new(watch: PullWatch, summary: Summary) -> Self {
        Preview {
            watch,
            summary,
            palette: Palette::for_choice(crate::palette::ThemeChoice::Dark, WindowAppearance::Dark),
            scroll: ScrollHandle::new(),
            reduce_motion: false,
        }
    }
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        use super::super::session_peek_frame::{Zones, frame, title_row};
        let (pull, foot) = body(&self.watch, &self.summary, self.palette)
            .map(|pull| (pull.body, pull.foot))
            .unzip();
        let zones = Zones {
            head: vec![title_row("Invite codes over HTTP".into(), Some("7m".into()), self.palette).into_any_element()],
            body: pull.into_iter().collect(),
            foot,
        };
        // A sidebar row truncates its text. The card must explicitly restore wrapping.
        let card = div().whitespace_nowrap().child(frame(
            zones,
            true,
            &self.scroll,
            self.reduce_motion,
            self.palette,
            window,
        ));
        // The card floats over the open session, as the sidebar draws it: a scroller sits behind it.
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .id("behind")
                    .absolute()
                    .inset_0()
                    .overflow_y_scroll()
                    .child(div().h(px(4000.)).debug_selector(|| "behind-content".into())),
            )
            .child(deferred(anchored().position(point(px(0.), px(0.))).child(card)).with_priority(1))
    }
}

/// A merged pull request with eight long reviews: its card is taller than the cap.
fn tall_pull() -> (PullWatch, Summary) {
    let reviews: Vec<_> = (0..8).map(|ix| serde_json::json!({
        "id": format!("review-{ix}"), "author": { "login": format!("reviewer-{ix}") },
        "state": "APPROVED",
        "body": "**Verdict: APPROVE.** This adds `GET /v1/invites` and [audited routes](https://example.com/routes). The preview must wrap onto several readable lines inside the card instead of clipping at its right edge."
    })).collect();
    let pull = pull_request::parse(serde_json::json!({
        "number": 42, "title": "feat(api): create, list and revoke invite codes over HTTP, with an audit trail",
        "url": "https://github.com/example/repo/pull/42", "state": "MERGED", "isDraft": false,
        "mergeable": "MERGEABLE", "latestReviews": reviews
    }))
    .unwrap();
    let summary = Summary::of(&pull);
    let watch = PullWatch {
        status: Some(pull),
        read_at: Some(code::now_ms()),
        ..PullWatch::default()
    };
    (watch, summary)
}

fn wheel(cx: &mut VisualTestContext, at: Point<Pixels>, dy: f32) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn pull_previews_wrap_inside_the_card_and_scroll_without_clipping(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (watch, summary) = tall_pull();
    let (_, cx) = cx.add_window_view(|_, _| Preview::new(watch, summary));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let card = cx.debug_bounds("session-peek-card").unwrap();
    assert_eq!(card.size.width, px(384.));
    assert_eq!(card.size.height, px(560.));
    for selector in ["session-peek-pull-title", "session-peek-review-0"] {
        let text = cx.debug_bounds(selector).expect(selector);
        assert!(text.size.height > px(18.), "{selector} wraps: {text:?}");
        assert!(
            text.left() >= card.left() && text.right() <= card.right(),
            "{selector} stays inside the card"
        );
    }
    let before = cx.debug_bounds("session-peek-review-0").unwrap();
    let behind = cx.debug_bounds("behind-content").unwrap();
    // Over the pinned head, the wheel scrolls nothing: not the body, and not the session under the card.
    let title = cx.debug_bounds("session-peek-title").unwrap();
    wheel(cx, title.center(), -180.);
    assert_eq!(cx.debug_bounds("session-peek-review-0").unwrap(), before);
    assert_eq!(cx.debug_bounds("behind-content").unwrap(), behind);
    // Over the body, it scrolls the body alone.
    let body = cx.debug_bounds("session-peek-body").unwrap();
    wheel(cx, body.center(), -180.);
    assert!(
        cx.debug_bounds("session-peek-review-0")
            .is_none_or(|after| after.top() < before.top())
    );
    assert_eq!(cx.debug_bounds("behind-content").unwrap(), behind);
}

#[gpui_kit::test]
fn a_tall_cards_title_and_action_stay_in_place_while_its_body_scrolls(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (watch, summary) = tall_pull();
    let (_, cx) = cx.add_window_view(|_, _| Preview {
        // The rule switches at once, so one frame shows it.
        reduce_motion: true,
        ..Preview::new(watch, summary)
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let card = cx.debug_bounds("session-peek-card").unwrap();
    let title = cx.debug_bounds("session-peek-title").unwrap();
    let open = cx.debug_bounds("session-peek-open-pull").unwrap();
    let review = cx.debug_bounds("session-peek-review-1").unwrap();
    assert!(
        cx.debug_bounds("session-peek-head-rule").is_none(),
        "no rule while the body is at its top"
    );
    let body = cx.debug_bounds("session-peek-body").unwrap();
    wheel(cx, body.center(), -120.);
    assert_eq!(cx.debug_bounds("session-peek-card").unwrap(), card);
    assert_eq!(cx.debug_bounds("session-peek-title").unwrap(), title);
    assert_eq!(cx.debug_bounds("session-peek-open-pull").unwrap(), open);
    for (name, bounds) in [("title", title), ("open button", open)] {
        assert!(
            bounds.top() >= card.top() && bounds.bottom() <= card.bottom(),
            "the {name} stays inside the card: {bounds:?} in {card:?}"
        );
    }
    let moved = cx.debug_bounds("session-peek-review-1").unwrap();
    assert_eq!(moved.top(), review.top() - px(120.), "the review scrolls with the body");
    assert!(
        cx.debug_bounds("session-peek-head-rule").is_some(),
        "a rule parts the head from the scrolled body"
    );
}

#[gpui_kit::test]
fn a_session_without_a_pull_request_has_no_foot(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (_, summary) = tall_pull();
    // The watch has not read a pull request.
    let (_, cx) = cx.add_window_view(|_, _| Preview {
        reduce_motion: true,
        ..Preview::new(PullWatch::default(), summary)
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("session-peek-title").is_some());
    assert!(cx.debug_bounds("session-peek-pull-footer").is_none());
    assert!(cx.debug_bounds("session-peek-open-pull").is_none());
    assert!(cx.debug_bounds("session-peek-head-rule").is_none());
}
