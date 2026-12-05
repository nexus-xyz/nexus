//! The Secrets tab (boards SEC-*, L-SECRETS): the project's secrets by name, with who changed each and when. No route
//! returns a value, so none is ever drawn. An admin adds one, replaces one and deletes one; a member reads the names
//! and is told whom to ask. The organization's shared secrets are counted on the side.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::glyph;
use super::view::{
    actions, body, empty_box, failure, info_line, lead, list, list_row, or_list, primary_small, side_box,
    skeleton_list, small_button, when,
};
use super::{Dialog, Menu, ProjectPage, Target};
use crate::models::project_parts_parse::SecretRow;
use crate::palette::Palette;

impl ProjectPage {
    pub(super) fn render_secrets(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        if let Target::Local { line, .. } = &self.target {
            return empty_box(
                "project-page-unavailable",
                line.clone(),
                "Project secrets come with cloud projects.",
                None,
                palette,
            )
            .into_any_element();
        }
        let name = self.name(cx);
        let mode = self.mode.read(cx);
        let Some(page) = self.gateway_id().and_then(|id| mode.page(id)) else {
            return skeleton_list(3, palette).into_any_element();
        };
        let Some(secrets) = page.secrets.value.clone() else {
            if let Some(error) = page.secrets.error.clone() {
                return failure(
                    "project-secrets-error",
                    "Secrets didn't load.",
                    error,
                    Some(actions(vec![
                        small_button(
                            "project-secrets-retry",
                            Some(Lucide::RefreshCw),
                            "Retry",
                            false,
                            true,
                            palette,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.retry(cx)))
                        .into_any_element(),
                    ])),
                    palette,
                )
                .into_any_element();
            }
            return skeleton_list(3, palette).into_any_element();
        };
        let refused = page.writes.secrets_line.clone();
        let writes_on = mode.writes_on();
        let shared = mode.org_secret_count();
        let admin = self.admin(cx);
        let mut column = v_flex();
        if let Some(line) = refused {
            let (bold, rest) = line
                .split_once(". ")
                .map_or((line.clone(), String::new()), |(a, b)| (format!("{a}."), b.to_string()));
            column = column.child(failure("project-secrets-refused", bold, rest, None, palette));
        }
        if !admin {
            let admins = self.admin_names(cx);
            column = column.child(info_line(
                "project-secrets-ask",
                Lucide::Lock,
                "Only project admins add or replace secrets.",
                (!admins.is_empty()).then(|| format!("Ask {}.", or_list(&admins))),
                None,
                palette,
            ));
        }
        let add = || {
            primary_small(
                "project-secrets-add",
                Some(Lucide::Plus),
                "Add a secret",
                writes_on,
                palette,
            )
            .when(writes_on, |add| {
                add.on_click(cx.listener(|this, _, window, cx| this.add_secret(window, cx)))
            })
        };
        if secrets.is_empty() {
            let shared_line = match shared {
                Some(0) => format!("{} has no shared secrets yet.", self.org),
                Some(1) => format!("Sessions still get {}'s 1 shared secret.", self.org),
                Some(count) => format!("Sessions still get {}'s {count} shared secrets.", self.org),
                None => format!("Sessions still get {}'s shared secrets.", self.org),
            };
            let text = if admin {
                format!("{shared_line} Add the keys only this project needs, such as a test database.")
            } else {
                shared_line
            };
            return column
                .child(empty_box(
                    "project-secrets-empty",
                    format!("No secrets in {name} yet"),
                    text,
                    admin.then(|| add().into_any_element()),
                    palette,
                ))
                .into_any_element();
        }
        if admin {
            let count = secrets.len();
            column = column.child(
                lead(
                    Some(format!("{count} {}.", if count == 1 { "secret" } else { "secrets" })),
                    format!("Every session in {name} gets them as environment values."),
                    palette,
                )
                .child(
                    small_button(
                        "project-secrets-add",
                        Some(Lucide::Plus),
                        "Add a secret",
                        false,
                        writes_on,
                        palette,
                    )
                    .when(writes_on, |add| {
                        add.on_click(cx.listener(|this, _, window, cx| this.add_secret(window, cx)))
                    }),
                ),
            );
        }
        let rows = secrets
            .iter()
            .enumerate()
            .map(|(ix, secret)| self.render_secret(ix, secret, admin && writes_on, palette, cx))
            .collect();
        column = column.child(list(rows, palette));
        let side = admin.then(|| {
            v_flex()
                .gap(px(12.))
                .child(side_box(
                    &format!("From {}", self.org),
                    match shared {
                        Some(0) => format!("{} has no shared secrets yet.", self.org),
                        Some(1) => "1 shared secret reaches every project's sessions too.".to_string(),
                        Some(count) => format!("{count} shared secrets reach every project's sessions too."),
                        None => "Shared secrets reach every project's sessions too.".to_string(),
                    },
                    palette,
                ))
                .child(side_box(
                    "Who sees values",
                    "No one, admins included. Admins replace them; sessions use them.",
                    palette,
                ))
                .into_any_element()
        });
        body(column, side).into_any_element()
    }

    fn render_secret(
        &self,
        ix: usize,
        secret: &SecretRow,
        controls: bool,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let by = secret
            .updated_by
            .as_deref()
            .map(|by| format!("Changed by {}", self.person_name(by, cx)));
        let at = secret.updated_at.as_deref().map(when);
        let detail = [by, at].into_iter().flatten().collect::<Vec<_>>().join(" · ");
        let tile = glyph(Lucide::Lock, palette.icon).size(px(14.)).into_any_element();
        let row = list_row(
            SharedString::from(format!("project-secret-{ix}")),
            tile,
            secret.name.clone(),
            detail,
            true,
            palette,
        );
        if !controls {
            return row.into_any_element();
        }
        let deleting = self
            .gateway_id()
            .and_then(|id| self.mode.read(cx).page(id))
            .is_some_and(|page| page.writes.deleting(&secret.name));
        if deleting {
            return row
                .child(div().text_size(px(12.)).text_color(palette.muted).child("Deleting…"))
                .into_any_element();
        }
        let name = secret.name.clone();
        let open = self.menu.as_ref() == Some(&Menu::Secret(name.clone()));
        let more = h_flex()
            .id(SharedString::from(format!("project-secret-more-{ix}")))
            .debug_selector(move || format!("project-secret-more-{ix}"))
            .relative()
            .flex_none()
            .p(px(4.))
            .rounded(px(crate::tokens::radius::INLINE))
            .when(open, |more| more.bg(palette.selected))
            .cursor_pointer()
            .hover(|style| style.bg(palette.hover))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click({
                let name = name.clone();
                cx.listener(move |this, _, _, cx| this.toggle_menu(Menu::Secret(name.clone()), cx))
            })
            .child(glyph(Lucide::Ellipsis, palette.icon).size(px(14.)))
            .when(open, |more| more.child(self.secret_menu(name, palette, cx)));
        row.child(more).into_any_element()
    }

    fn secret_menu(&self, name: String, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let replace = {
            let name = name.clone();
            super::super::sidebar::menu_row("project-secret-replace", Lucide::RefreshCw, "Replace", palette)
                .on_click(cx.listener(move |this, _, window, cx| this.replace_secret(name.clone(), window, cx)))
        };
        let delete = super::super::sidebar::menu_row_with_icon_color(
            "project-secret-delete",
            Lucide::Trash,
            div().text_color(palette.destructive).child("Delete"),
            palette.destructive,
        )
        .cursor_pointer()
        .hover(move |style| super::super::code_dock::menu_item_hover(style, palette))
        .on_click(cx.listener(move |this, _, _, cx| this.open_dialog(Dialog::DeleteSecret(name.clone()), cx)));
        let menu = super::super::code_dock::menu_box("project-secret-menu", 150., palette)
            .debug_selector(|| "project-secret-menu".into())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(replace)
            .child(delete);
        div()
            .absolute()
            .top(px(26.))
            .right_0()
            .child(
                deferred(
                    anchored()
                        .anchor(Anchor::TopRight)
                        .snap_to_window_with_margin(px(8.))
                        .child(menu),
                )
                .with_priority(1),
            )
            .into_any_element()
    }

    /// A person's name from the organization's people, else their id.
    pub(super) fn person_name(&self, id: &str, cx: &App) -> String {
        if self.person.as_deref() == Some(id) {
            return "you".into();
        }
        self.mode
            .read(cx)
            .org_people()
            .value
            .as_deref()
            .and_then(|people| people.iter().find(|person| person.id == id))
            .map_or_else(|| id.to_string(), |person| person.name.clone())
    }

    /// The project's admins by name, for "Ask …": its admin member rows and the organization's owners and admins.
    pub(super) fn admin_names(&self, cx: &App) -> Vec<String> {
        let mode = self.mode.read(cx);
        let people = mode.org_people().value.as_deref().unwrap_or(&[]);
        let mut names: Vec<String> = people
            .iter()
            .filter(|person| person.org_admin)
            .map(|person| person.name.clone())
            .collect();
        if let Some(rows) = self
            .gateway_id()
            .and_then(|id| mode.page(id))
            .and_then(|page| page.members.value.as_ref())
        {
            for row in rows
                .iter()
                .filter(|row| row.role == crate::models::project_create::MemberRole::Admin)
            {
                if let Some(person) = people.iter().find(|person| person.id == row.id)
                    && !names.contains(&person.name)
                {
                    names.push(person.name.clone());
                }
            }
        }
        names
    }
}
