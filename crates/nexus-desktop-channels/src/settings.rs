//! Local composer controls. Choosing an option never creates a Board post or a cloud turn.
use super::*;
use nexus_board_client::ThreadChoice;

#[derive(Clone, Debug)]
pub struct PlanModel {
    pub id: Option<String>,
    pub name: String,
    pub efforts: Vec<(&'static str, &'static str)>,
}

pub(super) const MODEL: char = 'm';
pub(super) const EFFORT: char = 'e';

pub(super) fn is_menu(kind: char) -> bool {
    matches!(kind, MODEL | EFFORT | '/')
}

/// Only a standalone command (optionally after the Nexus mention) belongs to the picker.
/// Quoted messages, code, and ordinary questions about a command are left alone.
pub(super) fn command(text: &str) -> Option<(char, &str)> {
    let mut text = text.trim_start();
    if let Some((tag, rest)) = text.split_once(char::is_whitespace)
        && tag.eq_ignore_ascii_case("@nexus")
    {
        text = rest.trim_start();
    }
    let (name, argument) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    let name = name.to_ascii_lowercase();
    match name.as_str() {
        "/model" => Some((MODEL, argument.trim())),
        "/effort" => Some((EFFORT, argument.trim())),
        prefix
            if prefix.starts_with('/')
                && argument.is_empty()
                && ("/model".starts_with(prefix) || "/effort".starts_with(prefix)) =>
        {
            Some(('/', text))
        }
        _ => None,
    }
}

pub(super) fn levels<'a>(models: &'a [PlanModel], choice: &ThreadChoice) -> &'a [(&'static str, &'static str)] {
    models
        .iter()
        .find(|m| m.id == choice.model)
        .map_or(&[], |m| m.efforts.as_slice())
}

fn set(choice: &mut ThreadChoice, models: &[PlanModel], kind: char, value: &str) -> bool {
    let next = (value != "default").then(|| value.to_string());
    match kind {
        MODEL if models.iter().any(|m| m.id == next) => {
            choice.model = next;
            if choice
                .effort
                .as_ref()
                .is_some_and(|e| !levels(models, choice).iter().any(|(v, _)| e == v))
            {
                choice.effort = None;
            }
        }
        EFFORT if next.is_none() || levels(models, choice).iter().any(|(v, _)| *v == value) => {
            choice.effort = next;
        }
        _ => return false,
    }
    true
}

impl Channels {
    pub(super) fn has_model_controls(&self, pane: Pane) -> bool {
        self.sessions.target.model_controls
            && self.plan_host()
            && self.can_request_turn(pane)
            && self.pane(pane).editor.edit.is_none()
    }

    pub(super) fn plan_models(&self, cx: &App) -> Vec<PlanModel> {
        match (&self.host, self.sessions.target.agent) {
            (Some(host), Some(agent)) => host.plan_models(agent, cx),
            _ => Vec::new(),
        }
    }

    pub(super) fn draft_choice(&self, pane: Pane) -> ThreadChoice {
        let saved = self
            .target(pane)
            .root
            .and_then(|root| self.sessions.links.get(&root)?.choice.clone());
        self.pane(pane)
            .editor
            .draft
            .choice
            .clone()
            .or(saved)
            .unwrap_or_default()
    }

    pub(super) fn choose_setting(
        &mut self,
        pane: Pane,
        kind: char,
        value: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.has_model_controls(pane) {
            return;
        }
        let mut choice = self.draft_choice(pane);
        let models = self.plan_models(cx);
        let field = self.pane_mut(pane);
        let is_command = command(&field.input.read(cx).value()).is_some();
        if kind == '/' {
            field.input.update(cx, |input, cx| {
                input.set_value(format!("{value} "), w, cx);
                let end = input.value().len();
                input.set_selected_range(end..end, cx);
                input.focus(w, cx);
            });
            field.editor.picker = Some(if value == "/model" { MODEL } else { EFFORT });
        } else {
            if !set(&mut choice, &models, kind, value) {
                field.editor.problem = Some("This option is no longer available. Choose another.".into());
                cx.notify();
                return;
            }
            field.editor.draft.choice = Some(choice);
            field.editor.picker = None;
            field.input.update(cx, |input, cx| {
                if is_command || input.value().trim().is_empty() {
                    input.set_value("@nexus ", w, cx);
                    let end = input.value().len();
                    input.set_selected_range(end..end, cx);
                }
                input.focus(w, cx);
            });
        }
        field.editor.problem = None;
        field.editor.completing = false;
        field.editor.reset_highlight();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{EFFORT, MODEL, PlanModel, ThreadChoice, command, set};

    #[test]
    fn only_local_model_commands_are_consumed() {
        assert_eq!(command("/model"), Some((MODEL, "")));
        assert_eq!(command(" @nexus /MODEL test-model "), Some((MODEL, "test-model")));
        assert_eq!(command(" @Nexus /effort high"), Some((EFFORT, "high")));
        assert_eq!(command("/mo"), Some(('/', "/mo")));
        for line in [
            "/models",
            "try /model",
            "> /effort low",
            "`/model`",
            "not@Nexus /model",
            "/modeling",
        ] {
            assert_eq!(command(line), None);
        }
    }

    #[test]
    fn a_new_model_keeps_only_supported_effort_and_default_resets_it() {
        let models = [
            PlanModel {
                id: None,
                name: "Default".into(),
                efforts: vec![("low", "Low"), ("high", "High")],
            },
            PlanModel {
                id: Some("other".into()),
                name: "Other".into(),
                efforts: vec![("high", "High")],
            },
        ];
        let mut choice = ThreadChoice::default();
        assert!(set(&mut choice, &models, EFFORT, "low"));
        assert!(set(&mut choice, &models, MODEL, "other"));
        assert_eq!(choice.effort, None);
        assert!(!set(&mut choice, &models, EFFORT, "unknown"));
        assert!(!set(&mut choice, &models, MODEL, "unknown"));
        assert_eq!(choice.model.as_deref(), Some("other"));
        assert!(choice.effort.is_none());
        assert!(set(&mut choice, &models, EFFORT, "high"));
        assert!(set(&mut choice, &models, MODEL, "default"));
        assert_eq!(choice.effort.as_deref(), Some("high"));
        assert!(set(&mut choice, &models, EFFORT, "default"));
        assert_eq!(choice, ThreadChoice::default());
    }
}
