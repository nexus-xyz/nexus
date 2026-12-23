//! The model panel's right pane for the shown row: the agent's mark, the model's name and its pin, whether it is in
//! use (with a "Use" button when it isn't), then the
//! local provider or the CLI subscription (or who pays, on a server), Reasoning, Speed and Permissions. The window
//! works out what the pane shows ([`DetailLook`]); a control asks it to [`ModelPanelHost::pick_detail`]. A control on
//! a row that is not picked picks it first, and the panel stays open.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::card_buttons::focusable_control;
use nexus_desktop_ui::model_panel_parts::{
    mode_segment, permissions_section, reasoning_choices, reasoning_section, section, segment, track,
};
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::tooltip;
use nexus_providers::InstanceId;
use nexus_session_types::event::{Effort, PermissionMode};

use nexus_desktop_ui::buttons::{focusable, primary_button};

use crate::host::ModelPanelHost;
use crate::model_row::LaunchRow;
use crate::panel_state::PanelEvent;

/// What a control in the pane picks for its row.
#[derive(Clone, Debug, PartialEq)]
pub enum DetailPick {
    /// Run on this local provider.
    Provider(InstanceId),
    /// Run this model of the picked local provider's server.
    ServerModel(String),
    /// Run on the agent's CLI subscription.
    Plan,
    /// This reasoning level; `None` is Default. `in_session` says the pane edits an open session.
    Effort { effort: Option<Effort>, in_session: bool },
    /// Fast mode on or off: for the open session, or for the new session when it starts.
    Fast(bool),
    /// This permission mode.
    Mode(PermissionMode),
}

/// A local provider the row's agent can run on.
pub struct ProviderLook {
    pub id: InstanceId,
    pub name: String,
    /// The form runs on it now.
    pub on: bool,
    /// Its server's models, with the picked one marked, when it is the picked provider and lists them.
    pub server_models: Vec<(String, bool)>,
}

/// One permission mode's button.
pub struct ModeLook {
    pub mode: PermissionMode,
    /// The hover: the mode's name, or what picking it restarts.
    pub hint: SharedString,
    pub on: bool,
}

/// What the pane shows, as the window works it out.
pub struct DetailLook {
    /// The agent's mark.
    pub mark: AnyElement,
    /// The model's name.
    pub name: String,
    /// The pin button; none in an open session.
    pub pin: Option<AnyElement>,
    /// A note for a row with no model of its own ("Uses Codex's configured model.").
    pub configured: Option<String>,
    /// The local providers to pick from (a new session on this computer).
    pub providers: Vec<ProviderLook>,
    /// The CLI subscription segment's words and whether it is picked.
    pub plan: Option<(String, bool)>,
    /// Who pays (a new session on a server).
    pub who_pays: Option<AnyElement>,
    /// The model's reasoning levels; Default comes first.
    pub efforts: Vec<(Effort, &'static str)>,
    /// The level picked now; `None` is Default.
    pub effort: Option<Effort>,
    /// Fast mode and its hint, on a model that has one: the open session's, or the new session's pick.
    pub speed: Option<(bool, String)>,
    /// The agent's permission modes.
    pub modes: Vec<ModeLook>,
    /// The picked mode's name and meaning.
    pub mode_words: (&'static str, &'static str),
    /// The pane edits an open session.
    pub in_session: bool,
    /// The pane's row is the one in use: its controls change it. When it isn't, the pane previews it with a "Use"
    /// button, and a control uses it first (`panel_state.rs`).
    pub in_use: bool,
    /// The name of the model in use, for a pane that previews another one.
    pub using: Option<String>,
}

/// A control's click: ask the window to pick `pick` for `row`.
fn pick<H: ModelPanelHost>(
    row: &LaunchRow,
    pick: DetailPick,
    cx: &mut Context<H>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let row = row.clone();
    cx.listener(move |this: &mut H, _: &ClickEvent, _, cx| this.pick_detail(row.clone(), pick.clone(), cx))
}

/// A segment that Tab reaches and a screen reader names. A press leaves the caret in the search, so the arrows still
/// move through the list.
fn reachable(segment: Stateful<Div>, name: impl Into<SharedString>, palette: Palette) -> Stateful<Div> {
    focusable(segment.role(Role::Button).aria_label(name), palette)
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

/// Under the head: "In use", or what is in use and a button that uses the shown model instead.
fn in_use_line<H: ModelPanelHost>(
    in_use: bool,
    using: Option<String>,
    name: &SharedString,
    palette: Palette,
    cx: &mut Context<H>,
) -> Div {
    let line = div().text_size(px(12.)).text_color(palette.faint);
    if in_use {
        return v_flex().child(line.debug_selector(|| "launch-detail-in-use".into()).child("In use"));
    }
    let words = match using {
        Some(using) => format!("Not in use · you use {using}"),
        None => "Not in use".to_string(),
    };
    v_flex().gap(px(8.)).items_start().child(line.child(words)).child(
        primary_button("launch-detail-use", format!("Use {name}"), palette)
            .debug_selector(|| "launch-detail-use".into())
            .on_click(cx.listener(|this: &mut H, _: &ClickEvent, window, cx| {
                this.panel_event(PanelEvent::UseShown, window, cx)
            })),
    )
}

/// The pane for `row`.
pub fn render_model_detail<H: ModelPanelHost>(
    row: LaunchRow,
    look: DetailLook,
    palette: Palette,
    cx: &mut Context<H>,
) -> Div {
    let in_session = look.in_session;

    // The head shows the agent's mark, the model's name and its pin.
    let name = SharedString::from(look.name);
    let head = h_flex()
        .gap(px(10.))
        .child(
            div()
                .flex_none()
                .size(px(30.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.))
                .bg(palette.raised)
                .child(look.mark),
        )
        .child(
            div()
                .id("launch-detail-name")
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_size(px(14.))
                .font_weight(FontWeight::MEDIUM)
                .child(tooltip::truncated("launch-detail-name-text", name.clone())),
        )
        .children(look.pin);
    let mut pane =
        v_flex()
            .p(px(14.))
            .gap(px(12.))
            .child(head)
            .child(in_use_line(look.in_use, look.using, &name, palette, cx));
    if let Some(note) = look.configured {
        pane = pane.child(div().text_size(px(12.)).text_color(palette.muted).child(note));
    }

    if !look.providers.is_empty() {
        let mut providers = v_flex().gap(px(6.)).child(section("Local provider", palette));
        for provider in look.providers {
            providers = providers.child(
                focusable_control(
                    segment(
                        SharedString::from(provider.id.as_str().to_string()),
                        provider.name.into_any_element(),
                        provider.on,
                        palette,
                    ),
                    palette.strong,
                )
                .on_click(pick(&row, DetailPick::Provider(provider.id), cx)),
            );
            for (model, on) in provider.server_models {
                providers = providers.child(
                    focusable_control(
                        segment(
                            SharedString::from(format!("server-model-{model}")),
                            model.clone().into_any_element(),
                            on,
                            palette,
                        ),
                        palette.strong,
                    )
                    .on_click(pick(&row, DetailPick::ServerModel(model), cx)),
                );
            }
        }
        pane = pane.child(providers);
    }

    if let Some((words, on)) = look.plan {
        pane = pane.child(
            v_flex().gap(px(6.)).child(section("CLI subscription", palette)).child(
                focusable_control(
                    segment("launch-local-plan".into(), words.into_any_element(), on, palette),
                    palette.strong,
                )
                .on_click(pick(&row, DetailPick::Plan, cx)),
            ),
        );
    }
    pane = pane.children(look.who_pays);

    // Reasoning: Default and the model's own levels.
    if !look.efforts.is_empty() {
        let buttons = reasoning_choices("launch-effort", &look.efforts, Effort::as_str)
            .into_iter()
            .map(|(id, effort, name)| {
                let level = segment(id, name.into_any_element(), look.effort == effort, palette);
                reachable(level, name, palette).on_click(pick(&row, DetailPick::Effort { effort, in_session }, cx))
            })
            .collect();
        pane = pane.child(reasoning_section(buttons, palette));
    }

    // Speed: fast mode, on a model that has one.
    if let Some((fast, hint)) = look.speed {
        let buttons = [(false, "Standard"), (true, "Fast")].map(|(on, name)| {
            let speed = segment(
                SharedString::from(if on {
                    "launch-speed-fast"
                } else {
                    "launch-speed-standard"
                }),
                h_flex()
                    .gap(px(4.))
                    .when(on, |content| content.child(Icon::new(Lucide::Zap).size(px(14.))))
                    .child(name)
                    .into_any_element(),
                fast == on,
                palette,
            );
            reachable(speed, name, palette).on_click(pick(&row, DetailPick::Fast(on), cx))
        });
        pane = pane.child(
            v_flex()
                .gap(px(6.))
                .child(section("Speed", palette))
                .child(track(palette).children(buttons))
                .child(div().text_size(px(12.)).text_color(palette.faint).child(hint)),
        );
    }

    // Permissions: one icon per mode, and the picked one's name and meaning under them. None where the pane's owner
    // has no modes to pick here (a bot's are its own setting).
    if look.modes.is_empty() {
        return pane;
    }
    let buttons = look
        .modes
        .into_iter()
        .map(|each| {
            let id = format!("launch-mode-{}", each.mode.as_str());
            let mode = mode_segment(id.into(), each.mode, each.hint.clone(), each.on, palette);
            reachable(mode, each.hint, palette).on_click(pick(&row, DetailPick::Mode(each.mode), cx))
        })
        .collect();
    pane.child(permissions_section(buttons, look.mode_words, palette))
}

#[cfg(all(test, feature = "native"))]
#[path = "model_detail_tests.rs"]
mod tests;
