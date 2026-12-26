//! "Allow Chrome on macOS to control this computer?" (`nexus_workbench::session_sync::control_ask`): asked by the app
//! itself when one of the person's devices without a grant here tries to control this computer. Only a yes here lets
//! it in. "Don't allow" keeps it out for a day; closing the window's question leaves it in Settings › Devices.
//!
//! While Remote control is off, the same view asks "Pixel 8 wants to use this computer"
//! (`nexus_workbench::device_link::turn_on`). "Turn on Remote control" does what the Settings › Devices switch does;
//! "Not now" quiets that phone for an hour.

use std::collections::HashSet;
use std::time::Duration;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::aimed::aimed;
use nexus_workbench::device_link::turn_on::TURN_ON_DETAIL;
use nexus_workbench::session_sync::control::{CONTROL_ASK_DETAIL, ControlAsk, Settings};
use nexus_workbench::session_sync::control_ask::ControllerAnswer;

use crate::pages::ui;

/// How "Turn on Remote control" turns it on: the switch, or, under the session server before the person's yes here,
/// "Enable Remote control on this computer?"'s yes, as Settings › Devices does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TurnOn {
    Switch,
    Consent,
}

fn turn_on_route(settings: &Settings) -> TurnOn {
    if settings.end_to_end != Some(true) && settings.consent != Some(true) {
        TurnOn::Consent
    } else {
        TurnOn::Switch
    }
}

/// How often the question looks for a new request while a Nexus window has the focus.
const LOOK: Duration = Duration::from_secs(3);
/// How often one read looks for the code runner's answer.
const ANSWER_POLL: Duration = Duration::from_millis(50);

/// The request the app asks about now: the newest one the person has not put off in this run.
fn next_ask(settings: &Settings, put_off: &HashSet<String>) -> Option<ControlAsk> {
    settings
        .asks
        .iter()
        .find(|ask| !put_off.contains(&ask.device_id))
        .cloned()
}

/// The question, as its own view.
#[derive(Default)]
pub struct ControlAskPrompt {
    ask: Option<ControlAsk>,
    /// A phone that asks to turn Remote control on, and how a yes turns it on.
    turn_on: Option<(ControlAsk, TurnOn)>,
    /// The requests the person closed with "Later" in this run: Settings › Devices still lists them.
    put_off: HashSet<String>,
    projects: Option<nexus_desktop_sessions::code_run::Projects>,
    /// When the app last signed in: "Enable Remote control on this computer?"'s yes needs a recent one.
    signed_in_at: Option<i64>,
    busy: bool,
    problem: Option<SharedString>,
    watching: bool,
}

impl ControlAskPrompt {
    /// Looks for requests while the app runs, at [`LOOK`] while a window has the focus.
    pub(super) fn watch(
        &mut self,
        projects: Option<nexus_desktop_sessions::code_run::Projects>,
        signed_in_at: Option<i64>,
        cx: &mut Context<Self>,
    ) {
        let Some(projects) = projects else {
            return;
        };
        self.projects = Some(projects.clone());
        self.signed_in_at = signed_in_at;
        if self.watching {
            return;
        }
        self.watching = true;
        cx.spawn(async move |prompt, cx| {
            loop {
                let mut answer = projects.code_control();
                let read = loop {
                    match answer.try_recv() {
                        Ok(Some(read)) => break read,
                        Ok(None) => cx.background_executor().timer(ANSWER_POLL).await,
                        Err(_) => break Err(String::new()),
                    }
                };
                let alive = prompt.update(cx, |prompt, cx| {
                    let Ok(settings) = read else { return };
                    if prompt.busy {
                        return;
                    }
                    prompt.show(&settings, cx);
                });
                if alive.is_err() {
                    return;
                }
                let wait = nexus_desktop_services::wakeups::pace(LOOK, cx);
                cx.background_executor().timer(wait).await;
            }
        })
        .detach();
    }

    /// Shows what `settings` asks about now: a device without a grant first, else a phone that asks to turn Remote
    /// control on. The two never wait together: one needs Remote control on, the other off.
    fn show(&mut self, settings: &Settings, cx: &mut Context<Self>) {
        let ask = next_ask(settings, &self.put_off);
        let turn_on = settings
            .turn_on_asks
            .first()
            .filter(|_| ask.is_none())
            .map(|phone| (phone.clone(), turn_on_route(settings)));
        if ask != self.ask || turn_on != self.turn_on {
            self.ask = ask;
            self.turn_on = turn_on;
            self.problem = None;
            cx.notify();
        }
    }

    /// "Turn on Remote control", or "Not now" on a phone's ask.
    fn turn_on_answer(&mut self, yes: bool, cx: &mut Context<Self>) {
        let (Some(projects), Some((phone, route))) = (self.projects.clone(), self.turn_on.clone()) else {
            return;
        };
        if self.busy {
            return;
        }
        self.busy = true;
        self.problem = None;
        let request = match (yes, route) {
            (false, _) => projects.dismiss_turn_on_ask(phone.device_id),
            (true, TurnOn::Switch) => projects.set_code_control(true),
            (true, TurnOn::Consent) => projects.answer_remote_control(true, self.signed_in_at),
        };
        cx.spawn(async move |this, cx| {
            let answer = request
                .await
                .unwrap_or_else(|_| Err("Code sessions did not answer.".into()));
            let updated = this.update(cx, |this, cx| {
                this.busy = false;
                match answer {
                    Ok(settings) => this.show(&settings, cx),
                    Err(error) => this.problem = Some(error.into()),
                }
                cx.notify();
            });
            if let Err(error) = updated {
                log::debug!("the Remote control question closed before its answer: {error}");
            }
        })
        .detach();
    }

    fn later(&mut self, cx: &mut Context<Self>) {
        if let Some(ask) = self.ask.take() {
            self.put_off.insert(ask.device_id);
        }
        cx.notify();
    }

    fn answer(&mut self, answer: ControllerAnswer, cx: &mut Context<Self>) {
        let (Some(projects), Some(ask)) = (self.projects.clone(), self.ask.clone()) else {
            return;
        };
        if self.busy {
            return;
        }
        self.busy = true;
        self.problem = None;
        let request = projects.answer_controller(ask.device_id, answer);
        cx.spawn(async move |this, cx| {
            let answer = request
                .await
                .unwrap_or_else(|_| Err("Code sessions did not answer.".into()));
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match answer {
                    Ok(settings) => this.show(&settings, cx),
                    Err(error) => this.problem = Some(error.into()),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for ControlAskPrompt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::pages::palette(cx);
        let (title, detail, actions) = if let Some(ask) = self.ask.clone() {
            let allow = if self.busy {
                ui::disabled_button("control-ask-allow", "Allow", palette)
            } else {
                ui::primary_button("control-ask-allow", "Allow", palette)
                    .on_click(cx.listener(|this, _, _, cx| this.answer(ControllerAnswer::Allow, cx)))
            };
            let actions = h_flex()
                .gap(px(8.))
                .justify_end()
                .child(
                    ui::ghost_button("control-ask-later", "Later", palette)
                        .on_click(cx.listener(|this, _, _, cx| this.later(cx))),
                )
                .child(
                    ui::ghost_button("control-ask-decline", "Don't allow", palette)
                        .on_click(cx.listener(|this, _, _, cx| this.answer(ControllerAnswer::Decline, cx))),
                )
                .child(aimed("control-ask-allow", &ask.device_id, allow));
            (ask.title(), CONTROL_ASK_DETAIL, actions)
        } else if let Some((phone, _)) = self.turn_on.clone() {
            let turn_on = if self.busy {
                ui::disabled_button("turn-on-ask-yes", "Turn on Remote control", palette)
            } else {
                ui::primary_button("turn-on-ask-yes", "Turn on Remote control", palette)
                    .on_click(cx.listener(|this, _, _, cx| this.turn_on_answer(true, cx)))
            };
            let actions = h_flex()
                .gap(px(8.))
                .justify_end()
                .child(
                    ui::ghost_button("turn-on-ask-not-now", "Not now", palette)
                        .on_click(cx.listener(|this, _, _, cx| this.turn_on_answer(false, cx))),
                )
                .child(aimed("turn-on-ask-yes", &phone.device_id, turn_on));
            (phone.turn_on_title(), TURN_ON_DETAIL, actions)
        } else {
            return div().into_any_element();
        };
        let dialog = v_flex()
            .id("control-ask-prompt")
            .occlude()
            .w(px(460.))
            .max_w(relative(0.94))
            .p(px(20.))
            .gap(px(12.))
            .rounded(px(14.))
            .bg(palette.pop)
            .shadow(palette.pop_shadow(palette.border))
            .text_color(palette.foreground)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.strong)
                    .child(title),
            )
            .child(div().text_size(px(13.)).text_color(palette.muted).child(detail))
            .when_some(self.problem.clone(), |dialog, problem| {
                dialog.child(div().text_size(px(12.)).text_color(palette.destructive).child(problem))
            })
            .child(actions);
        deferred(
            div()
                .id("control-ask-overlay")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .bg(palette.scrim)
                .flex()
                .items_center()
                .justify_center()
                .child(dialog),
        )
        .with_priority(3)
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{ControlAsk, HashSet, Settings, next_ask};

    fn ask(id: &str) -> ControlAsk {
        ControlAsk {
            device_id: id.into(),
            name: None,
            browser: true,
            asked_at: 1,
        }
    }

    #[test]
    fn the_app_asks_about_the_newest_request_the_person_did_not_put_off() {
        let settings = Settings {
            asks: vec![ask("dev_new"), ask("dev_old")],
            ..Settings::default()
        };
        assert_eq!(next_ask(&settings, &HashSet::new()), Some(ask("dev_new")));
        let later = HashSet::from(["dev_new".to_string()]);
        assert_eq!(
            next_ask(&settings, &later),
            Some(ask("dev_old")),
            "Later moves on to the next"
        );
        assert_eq!(next_ask(&Settings::default(), &HashSet::new()), None);
    }

    /// "Turn on Remote control" does what Settings › Devices does: before the person's yes to "Enable Remote control on
    /// this computer?", that yes; after it, or in an end-to-end organization, the switch.
    #[test]
    fn turning_on_from_a_phones_ask_goes_the_way_settings_goes() {
        use super::{TurnOn, turn_on_route};
        let with = |consent: Option<bool>, end_to_end: Option<bool>| Settings {
            consent,
            end_to_end,
            ..Settings::default()
        };
        assert_eq!(turn_on_route(&with(None, Some(false))), TurnOn::Consent);
        assert_eq!(
            turn_on_route(&with(Some(false), Some(false))),
            TurnOn::Consent,
            "after a no"
        );
        assert_eq!(turn_on_route(&with(Some(true), Some(false))), TurnOn::Switch);
        assert_eq!(turn_on_route(&with(None, Some(true))), TurnOn::Switch, "end-to-end");
    }
}
