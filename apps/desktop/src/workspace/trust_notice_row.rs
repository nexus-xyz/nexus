//! The session notice for a project nobody trusted yet (`nexus_workbench::claude_trust::trust_notice`), drawn with its
//! answer: Trust project and Keep off, in the session, instead of a pointer to the sidebar's project menu. The answer is
//! the menu's (`save_project_trust`), so it is the same per project, and it applies from the agent's next start: the
//! next message.
//!
//! Before the project's answer is read, the card offers both choices. Once the person answers, it says what happens now.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_workbench::claude_trust::TrustNotice;

use super::{Workspace, glyph};
use crate::i18n::tr;
use crate::palette::Palette;
use nexus_desktop_ui::card_buttons::answer_button;

/// What the card shows for the project's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    /// Never answered, or not read yet: both choices.
    Open,
    /// The answer is being saved.
    Saving,
    Trusted,
    KeptOff,
}

/// The card's state from the project's last read answer (`trusted`) and whether a save is under way.
pub(super) fn answer(trusted: Option<bool>, saving: bool) -> Answer {
    match (saving, trusted) {
        (true, _) => Answer::Saving,
        (false, Some(true)) => Answer::Trusted,
        (false, Some(false)) => Answer::KeptOff,
        (false, None) => Answer::Open,
    }
}

impl Workspace {
    /// The open session's project, which the notice is about.
    fn trust_notice_project(&self) -> Option<String> {
        self.code_session().map(|session| session.project_id.clone())
    }

    /// Reads the project's answer once per project, so a project trusted elsewhere shows as trusted here.
    fn read_trust_notice_answer(&mut self, project: &str, cx: &mut Context<Self>) {
        if self.claude_trust.read.contains_key(project) || !self.claude_trust.notice_reads.insert(project.to_string()) {
            return;
        }
        self.read_project_trust(project.to_string(), cx);
    }

    /// Trust project or Keep off, from the notice.
    fn answer_trust_notice(&mut self, trusted: bool, cx: &mut Context<Self>) {
        let Some(project) = self.trust_notice_project() else {
            return;
        };
        if self.claude_trust.saving.contains(&project) {
            return;
        }
        let Some(runs) = self.runs(&project) else {
            self.refuse_read_only(cx);
            return;
        };
        self.save_project_trust(vec![(project, runs)], trusted, false, cx);
    }

    pub(super) fn render_trust_notice(
        &self,
        ix: usize,
        notice: &TrustNotice,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let project = self.trust_notice_project();
        if let Some(project) = project
            .clone()
            .filter(|id| !self.claude_trust.read.contains_key(id) && !self.claude_trust.notice_reads.contains(id))
        {
            let this = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = this.update(cx, |this, cx| this.read_trust_notice_answer(&project, cx));
            });
        }
        let state = answer(
            project
                .as_deref()
                .and_then(|id| self.claude_trust.read.get(id))
                .and_then(|answer| answer.trusted),
            project
                .as_deref()
                .is_some_and(|id| self.claude_trust.saving.contains(id)),
        );
        let agent = notice.agent;
        let (icon, title) = match state {
            Answer::Trusted => (
                Lucide::ShieldCheck,
                tr("Trusted. {agent} loads this project's own settings from your next message.")
                    .replace("{agent}", agent),
            ),
            Answer::KeptOff => (
                Lucide::Shield,
                tr("Kept off. You can change this from the project's menu in the sidebar.").to_string(),
            ),
            Answer::Open | Answer::Saving => (
                Lucide::Shield,
                tr("{agent} uses only your own settings here").replace("{agent}", agent),
            ),
        };
        let head = h_flex()
            .gap(px(8.))
            .items_center()
            .child(glyph(icon, palette.faint))
            .child(div().text_size(px(13.)).text_color(palette.foreground).child(title));
        let open = matches!(state, Answer::Open | Answer::Saving);
        v_flex()
            .id(("trust-notice", ix))
            .debug_selector(move || format!("trust-notice-{ix}"))
            .w_full()
            .gap(px(8.))
            .py(px(6.))
            .child(head)
            .when(open, |card| {
                let enabled = state == Answer::Open && project.is_some();
                card.child(
                    div()
                        .pl(px(22.))
                        .text_size(px(12.))
                        .text_color(palette.muted)
                        .child(
                            tr("This project has its own {found}. Trust it only if you trust what its repository contains.")
                                .replace("{found}", &notice.found),
                        ),
                )
                .child(
                    h_flex()
                        .pl(px(22.))
                        .gap(px(8.))
                        .child(
                            answer_button(("trust-notice-trust", ix), tr("Trust project"), true, enabled, palette)
                                .debug_selector(move || format!("trust-notice-trust-{ix}"))
                                .when(enabled, |button| {
                                    button.on_click(cx.listener(|this, _, _, cx| this.answer_trust_notice(true, cx)))
                                }),
                        )
                        .child(
                            answer_button(("trust-notice-off", ix), tr("Keep off"), false, enabled, palette)
                                .when(enabled, |button| {
                                    button.on_click(cx.listener(|this, _, _, cx| this.answer_trust_notice(false, cx)))
                                }),
                        ),
                )
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Answer, answer};

    #[test]
    fn the_card_follows_the_projects_answer() {
        assert_eq!(answer(None, false), Answer::Open);
        assert_eq!(answer(Some(true), false), Answer::Trusted);
        assert_eq!(answer(Some(false), false), Answer::KeptOff);
        assert_eq!(
            answer(None, true),
            Answer::Saving,
            "a save under way offers no second answer"
        );
        assert_eq!(answer(Some(false), true), Answer::Saving);
    }
}

#[cfg(test)]
#[path = "trust_notice_row_tests.rs"]
mod view_tests;
