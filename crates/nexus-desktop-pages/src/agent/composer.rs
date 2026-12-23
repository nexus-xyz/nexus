//! The Assistant's composer on Desktop: the shared pieces (`nexus_desktop_assistant::thread_composer`) with this page's
//! calls, and the Runs on picker beside the model's.

use gpui_kit::component::input::TextareaState;
use gpui_kit::*;
#[cfg(any(test, feature = "test-support"))]
use nexus_desktop_assistant::thread_brief::Briefed as _;
#[cfg(any(test, feature = "test-support"))]
use nexus_desktop_assistant::thread_composer::no_model_note;
use nexus_desktop_assistant::thread_composer::{ComposerBox, Composes};
#[cfg(any(test, feature = "test-support"))]
use nexus_desktop_core::agent_composer as words;
use nexus_desktop_models::agent::Call;

use super::AgentPage;
use crate::assistant_views::{Reply, call};

impl Composes for AgentPage {
    fn boxed(&self) -> &ComposerBox {
        &self.boxed
    }

    fn boxed_mut(&mut self) -> &mut ComposerBox {
        &mut self.boxed
    }

    fn field(&self) -> &Entity<TextareaState> {
        &self.composer
    }

    fn org_name(&self) -> SharedString {
        self.ctx.org_name.clone().into()
    }

    fn answer_of(
        &self,
        asked: Call,
        window: &mut Window,
        cx: &mut Context<Self>,
        apply: impl FnOnce(&mut Self, Reply, &mut Window, &mut Context<Self>) + 'static,
    ) -> Task<()> {
        call(&self.ctx, asked, window, cx, apply)
    }

    fn other_menu_open(&self) -> bool {
        self.runs_on.open
    }

    fn close_other_menu(&mut self) {
        self.runs_on.open = false;
        self.runs_on.failure = None;
    }
}

/// What the workspace's tests read and press (`workspace/assistant_thread_tests.rs`).
#[cfg(any(test, feature = "test-support"))]
impl AgentPage {
    /// Read the brief now, as an hour away would.
    pub fn read_brief_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_brief(window, cx);
    }

    /// Today's brief, as the test reads it.
    pub fn brief(&self) -> Option<&nexus_assistant::agent_brief::Brief> {
        self.brief.shown.as_ref()
    }

    /// The Auto chip's word, or None while there is no chip.
    pub fn chip_label(&self) -> Option<String> {
        let view = self.boxed.model.as_ref()?;
        Some(words::chip_label(&view.model, &view.models))
    }

    /// The model menu's no-model line, or None while a model can be picked.
    pub fn model_note(&self) -> Option<String> {
        no_model_note(self.boxed.model.as_ref()?, &self.ctx.org_name)
    }

    /// The open menu's rows, by label.
    pub fn menu_labels(&self) -> Vec<String> {
        self.boxed
            .menu
            .as_ref()
            .map(|menu| menu.rows.iter().map(|row| row.label.clone()).collect())
            .unwrap_or_default()
    }

    /// The chips in the box: the skill, then the picks.
    pub fn chips(&self) -> Vec<String> {
        self.boxed
            .skill
            .iter()
            .map(|skill| format!("/{}", skill.id))
            .chain(self.boxed.picks.iter().map(|pick| format!("@{}", pick.label)))
            .collect()
    }

    /// Types `text` into the box, as the person does: the field's Change follows, which `set_value` does not send.
    pub fn type_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.put_text(text, text.len(), window, cx);
        self.composer_changed(window, cx);
    }

    /// The box's words.
    pub fn typed(&self, cx: &App) -> String {
        Composes::typed(self, cx)
    }

    /// Presses a key the menus or chips take; false when they do not take it (the text field would).
    pub fn press(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let wanted = self.composer_wants(key, self.typed(cx).trim().is_empty());
        if wanted {
            self.composer_key(key, window, cx);
        }
        wanted
    }

    /// Enter with no menu: send.
    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.send(window, cx);
    }

    /// Picks a model from the picker.
    pub fn pick_model(&mut self, model: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.choose_model(model, window, cx);
    }
}
