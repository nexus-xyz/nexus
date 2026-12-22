//! The prompt for a client that asks for outside access (the Nexus app's `ConsentPrompt`, `outside-access.tsx`), over
//! the window. Nothing runs for the client before the person approves. Deny or a click outside denies; Allow
//! read only grants reading; Allow read and act shows only when the client asked to act. A prompt nobody answers in
//! two minutes denies (`nexus_desktop_mcp::outside`). The same prompt asks the person to allow one start, stop, message
//! as them or approval answer (`nexus_desktop_mcp::outside::confirm`): Allow runs that call only.

use crate::workspace::glass::FloatingGround;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_mcp::outside::ConsentRequest;
use nexus_desktop_mcp::outside::grants::Scope;
use nexus_desktop_ui::aimed::aimed;
use nexus_workbench::hidden_chars::show_hidden;

use super::Workspace;

/// The prompt's title and what it says under it.
fn words(request: &ConsentRequest) -> (String, &'static str) {
    if let Some(action) = &request.action {
        return (
            format!("Let “{}” {action}?", request.client),
            "A program on this computer asks to act as you. Nexus cannot tell whether you or an agent started it: \
             allow only a request you just made.",
        );
    }
    let what = match request.scope {
        Scope::Act => "read, start, message and stop your Code sessions",
        Scope::Read => "read your Code sessions",
    };
    let client = show_hidden(&request.client);
    if request.from_session {
        return (
            format!("Allow an agent in a Nexus session, as “{client}”, to {what}?"),
            "A process that one of your Nexus sessions started asks for it, not you. Approve only if you asked that \
             agent for it. Revoke it any time in Settings, MCP servers.",
        );
    }
    (
        format!("Allow “{client}” to {what}?"),
        "A program on this computer asks for it. The name is what it says about itself: approve only a request you \
         just started. Sessions it starts follow your New session choices and never go above their permission mode. \
         Revoke it any time in Settings, MCP servers.",
    )
}

/// The prompt as its own view. What it shows is the runner's list of waiting requests, which the window reads when it
/// draws, so it holds the window (weakly) and no copy; an answer goes straight to the runner.
pub(super) struct OutsidePrompt {
    window: WeakEntity<Workspace>,
}

impl OutsidePrompt {
    pub(super) fn mount(cx: &mut Context<Workspace>) -> Entity<Self> {
        let window = cx.entity().downgrade();
        cx.new(|_| Self { window })
    }

    /// The first prompt waiting, while this build serves outside access.
    fn request(&self, cx: &App) -> Option<ConsentRequest> {
        self.window
            .read_with(cx, |workspace, _| {
                workspace.runner.as_ref()?.outside().pending().into_iter().next()
            })
            .ok()
            .flatten()
    }

    fn answer(&mut self, id: String, scope: Option<Scope>, cx: &mut Context<Self>) {
        let _ = self.window.read_with(cx, |workspace, _| {
            if let Some(runner) = &workspace.runner {
                runner.outside().answer(&id, scope);
            }
        });
        cx.notify();
    }
}

impl Render for OutsidePrompt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(request) = self.request(cx) else {
            return div().into_any_element();
        };
        // The workspace sets the window's colours before its children draw (`pages::Theme`).
        let palette = crate::pages::palette(cx);
        let (title, detail) = words(&request);
        let button = |id: &'static str, label: &'static str, primary: bool| {
            div()
                .id(id)
                .px(px(12.))
                .py(px(6.))
                .rounded(px(8.))
                .text_size(px(13.))
                .cursor_pointer()
                .when(primary, |button| {
                    button.bg(palette.primary).text_color(palette.primary_foreground)
                })
                .when(!primary, |button| {
                    button
                        .border_1()
                        .border_color(palette.border)
                        .text_color(palette.foreground)
                        .hover(|style| style.bg(palette.hover))
                })
                .child(label)
        };
        let id = request.id.clone();
        let deny = {
            let id = id.clone();
            cx.listener(move |this, _, _, cx| this.answer(id.clone(), None, cx))
        };
        let read = {
            let id = id.clone();
            cx.listener(move |this, _, _, cx| this.answer(id.clone(), Some(Scope::Read), cx))
        };
        let act = {
            let id = id.clone();
            cx.listener(move |this, _, _, cx| this.answer(id.clone(), Some(Scope::Act), cx))
        };
        // A call the person confirms: allowing it runs that one call, and grants nothing.
        let allow = {
            let id = id.clone();
            cx.listener(move |this, _, _, cx| this.answer(id.clone(), Some(Scope::Act), cx))
        };
        let confirms = request.action.is_some();
        let asks_to_act = request.scope == Scope::Act && !confirms;
        let dialog = v_flex()
            .id("outside-consent")
            .occlude()
            .w(px(448.))
            .max_w(relative(0.94))
            .p(px(20.))
            .gap(px(10.))
            .rounded(px(14.))
            .floating_ground(14., palette.pop, false, &palette)
            .shadow(palette.pop_shadow(palette.border))
            .text_color(palette.foreground)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.strong)
                    .child(title),
            )
            .child(div().text_size(px(13.)).text_color(palette.muted).child(detail))
            .child(
                h_flex()
                    .pt(px(6.))
                    .gap(px(8.))
                    .justify_end()
                    .child(button("outside-deny", "Deny", false).on_click(deny))
                    .when(confirms, |row| {
                        row.child(aimed(
                            "outside-allow",
                            &request.id,
                            button("outside-allow", "Allow", true)
                                .debug_selector(|| "outside-allow".into())
                                .on_click(allow),
                        ))
                    })
                    .when(!confirms, |row| {
                        row.child(aimed(
                            "outside-read",
                            &request.id,
                            button("outside-read", "Allow read only", !asks_to_act)
                                .debug_selector(|| "outside-read".into())
                                .on_click(read),
                        ))
                    })
                    .when(asks_to_act, |row| {
                        row.child(aimed(
                            "outside-act",
                            &request.id,
                            button("outside-act", "Allow read and act", true)
                                .debug_selector(|| "outside-act".into())
                                .on_click(act),
                        ))
                    }),
            );
        let outside_click = cx.listener(move |this, _, _, cx| this.answer(id.clone(), None, cx));
        deferred(
            div()
                .id("outside-overlay")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .bg(palette.scrim)
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(MouseButton::Left, outside_click)
                .child(dialog),
        )
        .with_priority(3)
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // `gpui_kit::*` brings GPUI's own `test` attribute: the standard one is meant here.
    use core::prelude::v1::test;

    #[test]
    fn the_prompt_says_what_the_client_asked_for() {
        let mut request = ConsentRequest {
            id: "c1".into(),
            client: "nexus CLI".into(),
            scope: Scope::Read,
            at: 0,
            from_session: false,
            action: None,
        };
        assert_eq!(words(&request).0, "Allow “nexus CLI” to read your Code sessions?");
        request.scope = Scope::Act;
        assert_eq!(
            words(&request).0,
            "Allow “nexus CLI” to read, start, message and stop your Code sessions?"
        );
        request.action = Some("stop session t_a".into());
        assert_eq!(words(&request).0, "Let “nexus CLI” stop session t_a?");
        request.action = None;
        request.client = "nexus\u{202E}CLI".into();
        assert!(words(&request).0.starts_with("Allow “nexus⟨U+202E⟩CLI” to"));
        // A session's process is named as such, whatever it calls itself.
        request.from_session = true;
        request.client = "nexus CLI in a session".into();
        let (title, detail) = words(&request);
        assert_eq!(
            title,
            "Allow an agent in a Nexus session, as “nexus CLI in a session”, to read, start, message and stop your Code sessions?"
        );
        assert!(detail.contains("not you"));
    }
}
