use core::prelude::v1::test;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::palette::{Palette, ThemeChoice};
use serde_json::json;

use super::{Choices, OnRequest, OpenRequest, Request, RequestAct, request_row};

/// One open request and one closed, with the same choices, and what the clicks said.
struct Card {
    choices: Choices,
    allow: FocusHandle,
    clicks: Rc<RefCell<Vec<(String, RequestAct)>>>,
}

impl Render for Card {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::for_choice(ThemeChoice::Light, WindowAppearance::Light);
        let clicks = self.clicks.clone();
        let on: OnRequest = Rc::new(move |id, act, _, _| clicks.borrow_mut().push((id.to_owned(), act)));
        let input = json!({"command": "npm test"});
        let row = |id: &'static str, open: Option<OpenRequest<'_>>| {
            let request = Request {
                id,
                agent: None,
                tool: "Bash",
                summary: "npm test",
                description: None,
                input: &input,
                review: Default::default(),
                cwd: Some("~/app".into()),
                busy: false,
                choices: self.choices,
                open,
            };
            let (row, footer) = request_row(request, &on, palette);
            div().child(row).children(footer)
        };
        let open = OpenRequest {
            mark: div().into_any_element(),
            title: "Claude Code wants to run a command".into(),
            error: None,
            rules: false,
            reasons: true,
            reason: None,
            allow: &self.allow,
            place: "On a cloud machine".into(),
        };
        div()
            .w(px(700.))
            .child(row("open", Some(open)))
            .child(row("closed", None))
    }
}

const BUTTONS: [&str; 6] = [
    "permission-allow-open",
    "permission-session-open",
    "permission-deny-open",
    "permission-reason-open-open",
    "permission-quick-allow-closed",
    "permission-quick-deny-closed",
];

fn shown(choices: Choices, cx: &mut TestAppContext) -> Vec<&'static str> {
    cx.update(gpui_kit::init);
    let (_, cx) = cx.add_window_view(|_, cx| Card {
        choices,
        allow: cx.focus_handle(),
        clicks: Rc::default(),
    });
    cx.run_until_parked();
    BUTTONS
        .into_iter()
        .filter(|name| cx.debug_bounds(name).is_some())
        .collect()
}

#[gpui_kit::test]
fn a_card_offers_only_what_the_agent_takes(cx: &mut TestAppContext) {
    let all = Choices {
        allow: true,
        session: true,
        deny: true,
    };
    assert_eq!(shown(all, cx), BUTTONS);
    let once = Choices { session: false, ..all };
    assert!(!shown(once, cx).contains(&"permission-session-open"));
    let deny_only = Choices {
        allow: false,
        session: false,
        deny: true,
    };
    assert_eq!(
        shown(deny_only, cx),
        [
            "permission-deny-open",
            "permission-reason-open-open",
            "permission-quick-deny-closed"
        ]
    );
}

#[gpui_kit::test]
fn a_click_names_its_own_request(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let clicks: Rc<RefCell<Vec<_>>> = Rc::default();
    let heard = clicks.clone();
    let (_, cx) = cx.add_window_view(|_, cx| Card {
        choices: Choices {
            allow: true,
            session: true,
            deny: true,
        },
        allow: cx.focus_handle(),
        clicks: heard,
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(400));
    for button in ["permission-quick-deny-closed", "permission-session-open"] {
        let at = cx.debug_bounds(button).expect("the button shows").center();
        cx.simulate_click(at, Modifiers::default());
    }
    assert_eq!(
        *clicks.borrow(),
        [
            ("closed".to_owned(), RequestAct::QuickDeny),
            ("open".to_owned(), RequestAct::AllowSession)
        ]
    );
}

#[gpui_kit::test]
fn a_press_allows_nothing_until_the_card_has_been_up_a_moment(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let clicks: Rc<RefCell<Vec<_>>> = Rc::default();
    let heard = clicks.clone();
    let (_, cx) = cx.add_window_view(|_, cx| Card {
        choices: Choices {
            allow: true,
            session: true,
            deny: true,
        },
        allow: cx.focus_handle(),
        clicks: heard,
    });
    cx.run_until_parked();
    let press = |cx: &mut VisualTestContext, button: &'static str| {
        let at = cx.debug_bounds(button).expect("the button shows").center();
        cx.simulate_click(at, Modifiers::default());
    };
    let allows = [
        "permission-allow-open",
        "permission-session-open",
        "permission-quick-allow-closed",
    ];
    for button in allows {
        press(cx, button);
    }
    assert_eq!(
        *clicks.borrow(),
        [],
        "the press was on its way to what was there before"
    );
    // A deny takes effect at once.
    press(cx, "permission-deny-open");
    assert_eq!(clicks.take(), [("open".to_owned(), RequestAct::Deny)]);
    cx.executor().advance_clock(Duration::from_millis(400));
    for button in allows {
        press(cx, button);
    }
    let acts: Vec<RequestAct> = clicks.borrow().iter().map(|(_, act)| *act).collect();
    assert_eq!(
        acts,
        [RequestAct::Allow, RequestAct::AllowSession, RequestAct::QuickAllow]
    );
}
