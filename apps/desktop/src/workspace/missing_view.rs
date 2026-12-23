//! The missing-folder dialog's own view: it owns the repository picked to run where it has no copy, and the place it
//! was picked for, and draws both steps: clone it there or run in the cloud, then the clone form. The window answers
//! its `MissingEvent`s, and hands it the clone form it opened for the second step ([`MissingDialog::set_form`]).

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::clone_form::CloneForm;
use super::server_folder::ServerFolder;
use super::{glyph, menu_item_hover};
use crate::cloud::CloudRepo;
use crate::motion;
use crate::palette::Palette;

/// What the person picked in the dialog's first step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MissingEvent {
    /// Clone to <place>: open the second step.
    Clone,
    /// Back to the two choices, from the second step.
    Back,
    /// Run in the cloud, with nothing downloaded.
    Cloud,
    /// No repository picked.
    Cancel,
    /// Clone the Gateway project on the server: its set-up dialog (board N2).
    SetUp,
    /// Use a folder already on the server: Project settings › Servers, picking one (board N2).
    Choose,
}

pub(super) struct MissingDialog {
    repo: CloudRepo,
    /// The server the repository was picked for; None for this computer.
    on: Option<String>,
    /// Where it is missing, as the dialog names it: "this computer" or the server's name.
    place: SharedString,
    /// The clone form the second step shows. The window owns the form (`clones.rs`); once it closes the form, the
    /// dialog is back on its first step.
    form: Option<MissingForm>,
    /// A Gateway project not set up on the server: the dialog sets up the whole project there, not one repository.
    set_up: Option<SetUpOn>,
}

/// The Gateway project the dialog sets up on a server (design `pag_CAq2QUD3PExg`, board N2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SetUpOn {
    /// `prj_…`.
    pub project: String,
    pub name: String,
    pub repos: usize,
    /// Where a clone goes, as `devbox:~/folder`.
    pub clone_to: String,
}

/// The line under the plain dialog's title: a clone on a server goes there, not here.
pub(super) fn plain_line(on_server: bool, place: &str) -> String {
    if on_server {
        format!("Clone it on {place}, or run the session in the cloud with nothing downloaded.")
    } else {
        "Clone it here, or run the session in the cloud with nothing downloaded.".into()
    }
}

/// What cloning a project on a server does (board N2).
pub(super) fn set_up_clone_hint(repos: usize) -> String {
    match repos {
        1 => "Its repository into one folder, then its setup".into(),
        n => format!("Its {n} repositories into one folder, then its setup"),
    }
}

/// The clone form in the dialog's second step: this computer's, or the server's field.
#[derive(Clone)]
pub(super) enum MissingForm {
    Here(WeakEntity<CloneForm>),
    Server(WeakEntity<ServerFolder>),
}

impl EventEmitter<MissingEvent> for MissingDialog {}

impl MissingDialog {
    pub(super) fn new(repo: CloudRepo, on: Option<String>, place: SharedString) -> Self {
        Self {
            repo,
            on,
            place,
            form: None,
            set_up: None,
        }
    }

    /// The dialog for a Gateway project not set up on the server (board N2).
    pub(super) fn setting_up(mut self, set_up: SetUpOn) -> Self {
        self.set_up = Some(set_up);
        self
    }

    pub(super) fn set_up_on(&self) -> Option<&SetUpOn> {
        self.set_up.as_ref()
    }

    /// The clone form the window opened in New session's project menu, for the second step.
    pub(super) fn set_form(&mut self, form: Option<MissingForm>, cx: &mut Context<Self>) {
        self.form = form;
        cx.notify();
    }

    /// The second step's form, while it is open: this computer's form, or the server's field once its clone form
    /// shows.
    fn open_form(&self, cx: &App) -> Option<AnyView> {
        match self.form.as_ref()? {
            MissingForm::Here(form) => form.upgrade().map(AnyView::from),
            MissingForm::Server(folder) => folder
                .upgrade()
                .filter(|folder| folder.read(cx).clone.is_some())
                .map(AnyView::from),
        }
    }

    /// Whether the dialog is on its second step, the clone form.
    pub(super) fn step_two(&self, cx: &App) -> bool {
        self.open_form(cx).is_some()
    }

    pub(super) fn repo(&self) -> &CloudRepo {
        &self.repo
    }

    pub(super) fn on(&self) -> Option<&str> {
        self.on.as_deref()
    }
}

impl Render for MissingDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::pages::palette(cx);
        let place = self.place.clone();
        // A step change fades the new step in over 160ms (`motion::UI`).
        if let Some(form) = self.open_form(cx) {
            let back = h_flex()
                .id("missing-back")
                .gap(px(6.))
                .px(px(4.))
                .h(px(24.))
                .rounded(px(6.))
                .text_size(px(12.5))
                .text_color(palette.muted)
                .cursor_pointer()
                .hover(|style| menu_item_hover(style, palette).text_color(palette.foreground))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(MissingEvent::Back)))
                .child(glyph(Lucide::ArrowLeft, palette.icon).size(px(14.)))
                .child(format!("Clone to {place}"));
            return motion::fade_in(
                div().child(v_flex().gap(px(8.)).child(back).child(form)),
                "missing-step-2",
            )
            .into_any_element();
        }
        if let Some(set_up) = &self.set_up {
            return motion::fade_in(
                div().child(render_set_up(set_up, &place, palette, cx)),
                "missing-set-up",
            )
            .into_any_element();
        }
        let line = plain_line(self.on.is_some(), &place);
        let first = v_flex()
            .gap(px(14.))
            .child(
                v_flex()
                    .gap(px(4.))
                    .px(px(4.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!("{} isn't on {place}", self.repo.name)),
                    )
                    .child(div().text_size(px(12.5)).text_color(palette.muted).child(line)),
            )
            .child(
                v_flex()
                    .gap(px(2.))
                    .child(
                        choice(
                            "missing-clone",
                            Lucide::Download,
                            format!("Clone to {place}"),
                            "Pick a folder, then the session starts there".into(),
                            None,
                            true,
                            palette,
                        )
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(MissingEvent::Clone))),
                    )
                    .child(
                        choice(
                            "missing-cloud",
                            Lucide::Cloud,
                            "Run in the cloud".into(),
                            "Nothing downloads to this computer".into(),
                            None,
                            false,
                            palette,
                        )
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(MissingEvent::Cloud))),
                    ),
            )
            .child(
                h_flex().justify_end().child(
                    h_flex()
                        .id("missing-cancel")
                        .gap(px(6.))
                        .h(px(28.))
                        .px(px(10.))
                        .rounded(px(6.))
                        .text_size(px(12.5))
                        .text_color(palette.muted)
                        .cursor_pointer()
                        .hover(|style| menu_item_hover(style, palette).text_color(palette.foreground))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(MissingEvent::Cancel)))
                        .child("Cancel")
                        .child(key_hint("esc", palette)),
                ),
            );
        motion::fade_in(div().child(first), "missing-step-1").into_any_element()
    }
}

/// The first step for a Gateway project not set up on server `place` (board N2): clone it there, or use a folder
/// already there. The footer says the message waits, and offers the cloud instead.
fn render_set_up(set_up: &SetUpOn, place: &str, palette: Palette, cx: &mut Context<MissingDialog>) -> Div {
    let footer_button = h_flex()
        .id("missing-cloud")
        .gap(px(6.))
        .h(px(28.))
        .px(px(10.))
        .rounded(px(6.))
        .text_size(px(12.5))
        .text_color(palette.muted)
        .cursor_pointer()
        .hover(|style| menu_item_hover(style, palette).text_color(palette.foreground))
        .on_click(cx.listener(|_, _, _, cx| cx.emit(MissingEvent::Cloud)))
        .child(glyph(Lucide::Cloud, palette.icon).size(px(14.)))
        .child("Run in the cloud instead");
    v_flex()
        .gap(px(14.))
        .child(
            v_flex()
                .gap(px(4.))
                .px(px(4.))
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(format!("{} isn't set up on {place}", set_up.name)),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(palette.muted)
                        .child("Set it up there once; this session and the next ones start in that folder."),
                ),
        )
        .child(
            v_flex()
                .gap(px(2.))
                .child(
                    choice(
                        "missing-set-up-clone",
                        Lucide::Download,
                        format!("Clone it on {place}"),
                        set_up_clone_hint(set_up.repos),
                        Some(set_up.clone_to.clone()),
                        true,
                        palette,
                    )
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(MissingEvent::SetUp))),
                )
                .child(
                    choice(
                        "missing-set-up-existing",
                        Lucide::FolderOpen,
                        format!("Use a folder already on {place}"),
                        "Nothing is copied.".into(),
                        None,
                        false,
                        palette,
                    )
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(MissingEvent::Choose))),
                ),
        )
        .child(
            h_flex()
                .gap(px(8.))
                .justify_between()
                .child(
                    div()
                        .px(px(4.))
                        .text_size(px(12.))
                        .text_color(palette.faint)
                        .child("Your message waits until it is set up."),
                )
                .child(footer_button),
        )
}

/// One of the dialog's choices: an icon, the action and what it means, with a path under it when it has one; the
/// default one carries Enter's mark.
fn choice(
    id: &'static str,
    icon: Lucide,
    title: String,
    hint: String,
    detail: Option<String>,
    default: bool,
    palette: Palette,
) -> Stateful<Div> {
    h_flex()
        .id(id)
        .gap(px(12.))
        .p(px(10.))
        .rounded(px(10.))
        .cursor_pointer()
        .when(default, |row| row.bg(palette.menu_hover))
        .hover(|style| menu_item_hover(style, palette))
        .child(
            div()
                .flex_none()
                .size(px(30.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.))
                .bg(palette.raised)
                .child(glyph(icon, palette.icon).size(px(15.))),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w(px(0.))
                .gap(px(1.))
                .child(div().text_size(px(13.5)).child(title))
                .child(div().text_size(px(12.)).text_color(palette.faint).child(hint))
                .children(detail.map(|detail| {
                    div()
                        .text_size(px(11.5))
                        .font_family(crate::pages::ui::MONO)
                        .text_color(palette.faint)
                        .truncate()
                        .child(detail)
                })),
        )
        .when(default, |row| row.child(key_hint("↵", palette)))
}

fn key_hint(key: &'static str, palette: Palette) -> Div {
    div()
        .flex_none()
        .px(px(5.))
        .py(px(1.))
        .rounded(px(4.))
        .bg(palette.raised)
        .text_size(px(11.))
        .text_color(palette.muted)
        .child(key)
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings GPUI's `test` macro in over the standard one.
    use super::{plain_line, set_up_clone_hint};
    use core::prelude::v1::test;

    #[test]
    fn the_plain_dialog_clones_on_the_server_it_was_picked_for() {
        assert!(plain_line(false, "this computer").starts_with("Clone it here,"));
        assert!(plain_line(true, "devbox").starts_with("Clone it on devbox,"));
    }

    #[test]
    fn a_project_s_clone_counts_its_repositories() {
        assert_eq!(set_up_clone_hint(1), "Its repository into one folder, then its setup");
        assert_eq!(
            set_up_clone_hint(3),
            "Its 3 repositories into one folder, then its setup"
        );
    }
}
