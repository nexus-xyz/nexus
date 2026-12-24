//! What a trusted project would run by itself: a hook, an MCP server, a rule that lets something run unasked. A new one
//! stays off until the person allows it (`nexus_workbench::claude_trust`). The session's notice draws each of them with
//! its exact command, its file, Allow and Keep off, and Project settings › This computer lists those of the folder, so
//! an answer can change later.
//!
//! The engine of this computer alone takes the answer. A session elsewhere shows the notice's words and no buttons.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_protocol::project_trust::{ProjectTrust, TrustKind, TrustThing};
use serde_json::{Value, json};

use super::glyph;
use super::project_settings_here::FolderThings;
use crate::i18n::tr;
use crate::palette::Palette;
use nexus_desktop_ui::card_buttons::answer_button;

pub(super) const READ: &str = "getProjectTrust";
pub(super) const ANSWER: &str = "answerProjectTrust";

/// Where the things are: a project's folder, or the folder of one of its sessions.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Place {
    pub(super) project: String,
    pub(super) session: Option<String>,
}

impl Place {
    pub(super) fn folder(project: &str) -> Self {
        Self {
            project: project.into(),
            session: None,
        }
    }

    pub(super) fn args(&self) -> Value {
        let mut args = json!({ "project": self.project });
        if let Some(session) = &self.session {
            args["session"] = session.as_str().into();
        }
        args
    }
}

/// The things as last read, by place.
#[derive(Default)]
pub(super) struct Things {
    pub(super) read: HashMap<Place, ProjectTrust>,
    /// A read or an answer under way. No answer goes out then.
    pub(super) busy: HashSet<Place>,
    /// The places that a session's notice asked for: each once.
    pub(super) asked: HashSet<Place>,
}

impl Things {
    /// The things of the project's own folder. None: not read yet, or there are none.
    pub(super) fn in_folder(&self, project: &str) -> Option<FolderThings> {
        let place = Place::folder(project);
        let trust = self.read.get(&place).filter(|trust| !trust.things.is_empty())?;
        Some(FolderThings {
            project: project.into(),
            things: trust.things.clone(),
            busy: self.busy.contains(&place),
        })
    }
}

/// Gets a thing's id, and whether it may run.
pub(super) type OnAnswer = Rc<dyn Fn(String, bool, &mut Window, &mut App)>;

/// The notice `ix` with the things of `trust` and their answers. None for the rest: the notice's words alone.
pub(super) fn card(
    ix: usize,
    notice: &str,
    answerable: Option<(&ProjectTrust, bool, OnAnswer)>,
    palette: Palette,
) -> AnyElement {
    let card = v_flex()
        .id(("new-things", ix))
        .debug_selector(move || format!("new-things-{ix}"))
        .w_full()
        .gap(px(8.))
        .py(px(6.));
    let small = || div().pl(px(22.)).text_size(px(12.)).text_color(palette.muted);
    let Some((trust, enabled, answer)) = answerable else {
        let words = notice.lines().map(|line| small().child(line.to_string()));
        return card.children(words).into_any_element();
    };
    let waits = trust.things.iter().any(|thing| thing.allowed.is_none());
    let title = match waits {
        true => tr("New in this project, and off until you allow it"),
        false => tr("You answered everything new in this project"),
    };
    // What was allowed before is no news in a session. Project settings list all of it.
    let news = trust.things.iter().filter(|thing| thing.allowed != Some(true));
    let shown: Vec<TrustThing> = news.cloned().collect();
    let meaning = "Allow lets it run on this computer, in every copy of this project, from the agent's next start. Allow \
                   only what you know.";
    card.child(
        h_flex()
            .gap(px(8.))
            .items_center()
            .child(glyph(Lucide::Shield, palette.faint))
            .child(div().text_size(px(13.)).text_color(palette.foreground).child(title)),
    )
    .when(waits, |card| card.child(small().child(tr(meaning))))
    .children(all_or_nothing(trust).map(|words| small().child(words)))
    .child(
        div()
            .pl(px(22.))
            .child(thing_rows(ix, &shown, enabled, palette, answer)),
    )
    .into_any_element()
}

/// What an agent that cannot leave out one thing does until then.
fn all_or_nothing(trust: &ProjectTrust) -> Option<String> {
    let off = trust.things.iter().filter(|thing| thing.allowed != Some(true));
    let agents: HashSet<&str> = off.flat_map(|thing| thing.agents.iter().map(String::as_str)).collect();
    let whole = trust
        .all_or_nothing
        .iter()
        .filter(|agent| agents.contains(agent.as_str()));
    let names: Vec<String> = whole.map(|agent| name(agent)).collect();
    (!names.is_empty()).then(|| {
        tr("{agents} cannot leave out one part, so all of the project's settings for it stay off until you allow each of them.")
            .replace("{agents}", &names.join(", "))
    })
}

fn name(agent: &str) -> String {
    nexus_workbench::event::SessionAgent::parse(agent).map_or_else(
        || agent.to_string(),
        |agent| crate::agents::ui(agent).short_name().to_string(),
    )
}

/// What a thing is, in the person's words.
fn kind(kind: &TrustKind) -> &'static str {
    match kind {
        TrustKind::Hook => "Command that runs by itself",
        TrustKind::Server => "MCP server",
        TrustKind::Rule => "Runs without asking you",
        TrustKind::Plugin => "Plugin",
        TrustKind::Skill => "Skill that runs something",
        _ => "Setting",
    }
}

/// A row for each thing: what it is, its file, its exact text, and the answers. `group` tells two lists apart.
pub(super) fn thing_rows(
    group: usize,
    things: &[TrustThing],
    enabled: bool,
    palette: Palette,
    on_answer: OnAnswer,
) -> Div {
    v_flex()
        .w_full()
        .gap(px(10.))
        .children(things.iter().enumerate().map(|(ix, thing)| {
            let state = match (&thing.id, thing.allowed) {
                (None, _) => Some("Nexus cannot read it, so it stays off"),
                (_, Some(true)) => Some("Allowed"),
                (_, Some(false)) => Some("Kept off"),
                (_, None) => None,
            };
            let head = format!("{} · {}", tr(kind(&thing.kind)), thing.file);
            let button = |allow: bool| {
                let id = thing.id.clone().filter(|_| thing.allowed != Some(allow))?;
                let (key, label) = if allow {
                    ("allow", "Allow")
                } else {
                    ("keep-off", "Keep off")
                };
                let on_answer = on_answer.clone();
                let main = allow && thing.allowed.is_none();
                Some(
                    answer_button(
                        SharedString::from(format!("thing-{key}-{group}-{ix}")),
                        tr(label),
                        main,
                        enabled,
                        palette,
                    )
                    .debug_selector(move || format!("thing-{key}-{group}-{ix}"))
                    .when(enabled, |button| {
                        button.on_click(move |_, window, cx| on_answer(id.clone(), allow, window, cx))
                    }),
                )
            };
            v_flex()
                .gap(px(4.))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .text_size(px(12.))
                        .text_color(palette.muted)
                        .child(div().min_w(px(0.)).child(head))
                        .children(state.map(|state| div().text_color(palette.faint).child(tr(state)))),
                )
                .child(
                    div()
                        .debug_selector(move || format!("thing-text-{group}-{ix}"))
                        .font_family(crate::pages::ui::MONO)
                        .text_size(px(12.))
                        .text_color(palette.foreground)
                        .children(thing.text.lines().map(|line| div().child(line.to_string()))),
                )
                .child(h_flex().gap(px(8.)).children(button(true)).children(button(false)))
        }))
}

#[cfg(test)]
#[path = "new_things_tests.rs"]
mod tests;
