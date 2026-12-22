use std::collections::VecDeque;

use super::{Asked, Driver, Out, PermissionMode, PromptState, Value, WbEvent, field, json, option};

const MODES: [PermissionMode; 5] = [
    PermissionMode::Plan,
    PermissionMode::Default,
    PermissionMode::AcceptEdits,
    PermissionMode::Auto,
    PermissionMode::BypassPermissions,
];

#[derive(Clone, Copy, PartialEq, Eq)]
struct Settings {
    native: &'static str,
    option: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Part {
    Native(&'static str),
    Option(&'static str),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Change {
    request: Option<String>,
    target: PermissionMode,
    before: Option<PermissionMode>,
    remaining: VecDeque<Part>,
    refused: Option<String>,
}

#[derive(Default)]
pub(super) struct State {
    current: Option<Settings>,
    expected: Option<Part>,
    changed_unconfirmed: bool,
    waiting: VecDeque<(String, PermissionMode)>,
}

impl Driver {
    fn settings_for(&self, mode: PermissionMode) -> Option<Settings> {
        Some(Settings {
            native: (self.profile.modes?.requested)(mode, self.auto_offered)?,
            option: (self.profile.mode_option.as_ref()?.value)(mode)?,
        })
    }

    fn mode_for(&self, settings: Settings) -> Option<PermissionMode> {
        MODES
            .into_iter()
            .find(|mode| self.settings_for(*mode) == Some(settings))
    }

    pub(super) fn read_opening_mode_option(
        &mut self,
        result: &Value,
        observed: Option<PermissionMode>,
    ) -> Result<(), String> {
        let config = self.profile.mode_option.as_ref().expect("mode option");
        let read = option(result, config.option).and_then(|option| field(option, "currentValue"));
        let value = MODES
            .into_iter()
            .filter_map(config.value)
            .find(|value| Some(*value) == read);
        let Some(value) = value else {
            return Err(format!(
                "The agent did not report a supported value for {}.",
                config.option
            ));
        };
        let Some(native) = observed.and_then(|mode| (self.profile.modes?.native)(mode)) else {
            return Err("The agent did not report a supported mode.".into());
        };
        self.mode_settings.current = Some(Settings { native, option: value });
        Ok(())
    }

    pub(super) fn changing_mode_option(&self) -> bool {
        self.mode_settings.expected.is_some() || !self.mode_settings.waiting.is_empty()
    }

    pub(super) fn queue_mode_option(&mut self, request: String, mode: PermissionMode) -> Vec<Out> {
        if self.settings_for(mode).is_none() {
            return vec![Out::Ack {
                request_id: request,
                error: Some(format!("{} does not offer this permission mode.", self.profile.name)),
            }];
        }
        self.mode_settings.waiting.push_back((request, mode));
        self.next_mode_option()
    }

    pub(super) fn next_mode_option(&mut self) -> Vec<Out> {
        if self.mode_settings.current.is_none() || self.mode_settings.expected.is_some() {
            return Vec::new();
        }
        self.mode_settings
            .waiting
            .pop_front()
            .map_or_else(Vec::new, |(request, mode)| self.start_mode_option(Some(request), mode))
    }

    pub(super) fn start_mode_option(&mut self, request: Option<String>, target: PermissionMode) -> Vec<Out> {
        let Some(to) = self.settings_for(target) else {
            return self.fail_mode_option(request, "This mode is unavailable.");
        };
        let from = self.mode_settings.current.expect("opening mode settings");
        let before = self.mode_for(from);
        let native = Part::Native(to.native);
        let option = Part::Option(to.option);
        let remaining = if from.native == to.native {
            VecDeque::from([option])
        } else if from.option == to.option {
            VecDeque::from([native, option])
        } else {
            let native_first = self.mode_for(Settings {
                native: to.native,
                option: from.option,
            });
            let option_first = self.mode_for(Settings {
                native: from.native,
                option: to.option,
            });
            let ceiling = before.map_or(target.rank(), |mode| mode.rank().max(target.rank()));
            let safe = |mode: Option<PermissionMode>| mode.map(PermissionMode::rank).filter(|rank| *rank <= ceiling);
            match (safe(native_first), safe(option_first)) {
                (Some(native_rank), Some(option_rank)) if native_rank <= option_rank => {
                    VecDeque::from([native, option])
                }
                (_, Some(_)) => VecDeque::from([option, native]),
                (Some(_), None) => VecDeque::from([native, option]),
                (None, None) => {
                    return self.finish_mode_option(
                        Change {
                            request,
                            target,
                            before,
                            remaining: VecDeque::new(),
                            refused: None,
                        },
                        Some("No supported intermediate mode is available."),
                    );
                }
            }
        };
        vec![self.send_mode_part(Change {
            request,
            target,
            before,
            remaining,
            refused: None,
        })]
    }

    fn send_mode_part(&mut self, mut change: Change) -> Out {
        let part = change.remaining.pop_front().expect("remaining mode setting");
        self.mode_settings.expected = Some(part);
        self.mode_settings.changed_unconfirmed = false;
        let asked = Asked::ModePart(change, part);
        match part {
            Part::Native(mode) => {
                let params = json!({ "sessionId": self.session, "modeId": mode });
                self.request(asked, "session/set_mode", params)
            }
            Part::Option(value) => {
                let option = self.profile.mode_option.as_ref().expect("mode option").option;
                self.set_option(asked, option, value).expect("open session")
            }
        }
    }

    pub(super) fn answered_mode_part(
        &mut self,
        change: Change,
        part: Part,
        message: &Value,
        result: &Value,
        error: Option<String>,
    ) -> Vec<Out> {
        if let Some(error) = error {
            if change.refused.is_some() || self.mode_settings.changed_unconfirmed {
                return self.fail_mode_option(change.request, "The agent's current mode could not be confirmed.");
            }
            return self.finish_mode_option(change, Some(&error));
        }
        let option_id = self.profile.mode_option.as_ref().expect("mode option").option;
        let current = self.mode_settings.current.expect("opening mode settings");
        let next = current.with(part);
        let native_report = reported_native(result);
        let option_report = option(result, option_id);
        let confirmed = message["jsonrpc"] == "2.0"
            && result.is_object()
            && native_report.is_none_or(|reported| reported.as_str() == Some(next.native))
            && option_report.is_none_or(|reported| field(reported, "currentValue") == Some(next.option))
            && (!matches!(part, Part::Option(_)) || option_report.is_some());
        if !confirmed {
            return self.fail_mode_option(
                change.request,
                &format!("The agent did not confirm the requested mode or {option_id} value."),
            );
        }
        self.mode_settings.current = Some(next);
        if change.remaining.is_empty() {
            self.finish_mode_option(change, None)
        } else {
            vec![self.send_mode_part(change)]
        }
    }

    fn finish_mode_option(&mut self, mut change: Change, reason: Option<&str>) -> Vec<Out> {
        self.mode_settings.expected = None;
        if change.request.is_none()
            && let Some(reason) = reason
        {
            return self.fail_mode_option(None, reason);
        }
        let current = self.mode_settings.current.expect("opening mode settings");
        let Some(actual) = self.mode_for(current) else {
            return self.fail_mode_option(change.request, "The agent's current mode could not be confirmed.");
        };
        if let Some(reason) = reason
            && let Some(before) = change.before.filter(|before| before.rank() < actual.rank())
            && let Some(previous) = self.settings_for(before)
        {
            let restore = if current.native == previous.native {
                Part::Option(previous.option)
            } else {
                Part::Native(previous.native)
            };
            change.remaining = VecDeque::from([restore]);
            change.refused = Some(reason.into());
            return vec![self.send_mode_part(change)];
        }

        let reason = reason.or(change.refused.as_deref());
        let mut out = Vec::new();
        if let Some(request_id) = change.request {
            if reason.is_some() && Some(actual) == change.before && actual.rank() > change.target.rank() {
                return self.fail_mode_option(Some(request_id), "The agent did not take the stricter mode.");
            }
            out.push(Out::Ack {
                request_id,
                error: reason.map(String::from),
            });
            if reason.is_some() {
                out.push(Out::Event(WbEvent::notice(format!(
                    "The mode change failed. {} is in {} mode.",
                    self.profile.name,
                    actual.as_str(),
                ))));
            }
        }
        self.mode = actual;
        self.in_force = (0, actual);
        out.push(Out::Observe(json!({"permissions": actual.as_str()})));
        out.extend(self.next_mode_option());
        out.extend(self.send_deferred());
        out
    }

    pub(super) fn fail_mode_option(&mut self, request: Option<String>, reason: &str) -> Vec<Out> {
        let mut out = if self.prompt_state != PromptState::Idle || self.own_turn || !self.asking.is_empty() {
            self.cancel()
        } else {
            Vec::new()
        };
        let pending = self.asked.values().filter_map(|asked| match asked {
            Asked::ModePart(change, _) => change.request.clone(),
            _ => None,
        });
        let waiting = self.mode_settings.waiting.drain(..).map(|(request, _)| request);
        out.extend(
            request
                .into_iter()
                .chain(pending)
                .chain(waiting)
                .map(|request_id| Out::Ack {
                    request_id,
                    error: Some(reason.into()),
                }),
        );
        if !self.first_prompt_sent {
            out.extend(self.refuse_opening_mode(reason));
        } else {
            out.extend(self.fail_opening(format!("{} stopped. {reason}", self.profile.name)));
        }
        out
    }

    pub(super) fn check_mode_update(&mut self, update: &Value) -> Vec<Out> {
        let Some(current) = self.mode_settings.current else {
            return Vec::new();
        };
        let kind = field(update, "sessionUpdate");
        if !matches!(kind, Some("current_mode_update" | "config_option_update")) {
            return Vec::new();
        }
        let config = self.profile.mode_option.as_ref().expect("mode option");
        let native = reported_native(update).or_else(|| (kind == Some("current_mode_update")).then_some(&Value::Null));
        let read_native = native.map_or(Some(current.native), Value::as_str);
        let read_option =
            option(update, config.option).map_or(Some(current.option), |reported| field(reported, "currentValue"));
        let matches = |settings: Settings| read_native == Some(settings.native) && read_option == Some(settings.option);
        if matches(current) {
            return Vec::new();
        }
        if self
            .mode_settings
            .expected
            .is_some_and(|part| matches(current.with(part)))
        {
            self.mode_settings.changed_unconfirmed = true;
            return Vec::new();
        }
        if let Some(previous) = self.mode_for(current)
            && let Some((mode, settings)) = MODES.into_iter().find_map(|mode| {
                self.settings_for(mode)
                    .filter(|settings| mode.rank() < previous.rank() && matches(*settings))
                    .map(|settings| (mode, settings))
            })
        {
            self.mode_settings.current = Some(settings);
            self.mode = mode;
            self.in_force = (0, mode);
            return vec![Out::Observe(json!({"permissions": mode.as_str()}))];
        }
        self.fail_mode_option(None, "The agent reported an unexpected permission setting.")
    }
}

impl Settings {
    fn with(self, part: Part) -> Self {
        match part {
            Part::Native(native) => Self { native, ..self },
            Part::Option(option) => Self { option, ..self },
        }
    }
}

fn reported_native(message: &Value) -> Option<&Value> {
    message
        .get("currentModeId")
        .or_else(|| message.pointer("/modes/currentModeId"))
        .or_else(|| option(message, "mode").map(|option| &option["currentValue"]))
}
