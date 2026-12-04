//! How New project's people and teams look (design `pag_efI7bKnKBTc3`, M4-PEOPLE-2 and M4-PEOPLE-ALL): "Add people
//! or teams", with under it a checklist that stays open while the person picks (Everyone in the organization on top,
//! then teams, then people; its foot says what is picked, with Clear and Done), then the creator and, once the
//! checklist closes, what was picked (Everyone as one row). The model is `new_project_people.rs`.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::glyph;
use super::new_project::{Load, NewProjectDialog, Picker};
use super::new_project_people::count;
use super::new_project_view::{avatar, checkbox, label, name_with, pick_row, picker_box, quiet_text};
use super::project_dialog::view::project_button;
use crate::models::project_create::{Candidate, MemberPick, MemberRole, Subject};
use crate::palette::Palette;

/// The role menu's id for the Everyone row.
const EVERYONE: &str = "everyone";

impl NewProjectDialog {
    /// "People and teams", with Clear once anything is picked.
    pub(super) fn render_people_label(&self, palette: Palette, cx: &Context<Self>) -> Div {
        label("People and teams", None, palette).when(self.any_member(), |row| {
            row.child(div().flex_1()).child(
                div()
                    .id("new-project-clear-people")
                    .debug_selector(|| "new-project-clear-people".into())
                    .cursor_pointer()
                    .text_color(palette.secondary)
                    .hover(|style| style.text_color(palette.foreground))
                    .child("Clear")
                    .on_click(cx.listener(|this, _, _, cx| this.clear_members(cx))),
            )
        })
    }

    pub(super) fn render_members(&self, palette: Palette, cx: &Context<Self>) -> AnyElement {
        let you = self.who.name.clone();
        let mut members = v_flex().child(
            pick_row("new-project-you", palette)
                .debug_selector(|| "new-project-you".into())
                .child(avatar(&you, false, palette))
                .child(name_with(you.into(), Some("you".into()), palette))
                .child(quiet_text("Admin", palette)),
        );
        let open = self.picker == Some(Picker::People);
        // While the checklist is open, its ticks and foot show the picks, and the rows come after Done: a pick never
        // changes the dialog's height, so the checklist never moves under the pointer.
        if !open {
            if let Some(role) = self.everyone {
                members = members.child(self.render_everyone_row(role, palette, cx));
            }
            for member in &self.members {
                members = members.child(self.render_member_row(member, palette, cx));
            }
        }
        // The "Add" row and the picker are one field: a press anywhere else closes the picker.
        let mut field = v_flex()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_picker(Picker::People, cx)))
            .child(
                pick_row("new-project-add-people", palette)
                    .debug_selector(|| "new-project-add-people".into())
                    .cursor_pointer()
                    .text_color(palette.muted)
                    .when(open, |row| row.bg(palette.selected))
                    .child(
                        div()
                            .w(px(20.))
                            .flex()
                            .justify_center()
                            .child(glyph(Lucide::Plus, palette.icon)),
                    )
                    .child("Add people or teams")
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_picker(Picker::People, window, cx))),
            );
        if open {
            field = field.child(self.render_people_picker(palette, cx));
        }
        v_flex().child(field).child(members).into_any_element()
    }

    /// Everyone, picked: one row for the whole organization, with one role for all and × to take it off.
    fn render_everyone_row(&self, role: MemberRole, palette: Palette, cx: &Context<Self>) -> AnyElement {
        let people = self.everyone_people().map(|people| people.len()).unwrap_or_default();
        let row = pick_row("new-project-member-everyone", palette)
            .debug_selector(|| "new-project-member-everyone".into())
            .child(org_avatar(palette))
            .child(name_with(
                format!("Everyone in {}", self.who.org).into(),
                Some(count(people, "person", "people").into()),
                palette,
            ))
            .child(role_button(EVERYONE, role, palette, cx))
            .child(remove_button(EVERYONE, palette).on_click(cx.listener(|this, _, _, cx| this.toggle_everyone(cx))));
        let mut block = v_flex().child(row);
        if self.role_menu.as_deref() == Some(EVERYONE) {
            block = block.children([MemberRole::Member, MemberRole::Admin].map(|choice| {
                role_choice(EVERYONE, choice, role == choice, palette)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_everyone_role(choice, cx)))
            }));
        }
        block.into_any_element()
    }

    fn render_member_row(&self, member: &MemberPick, palette: Palette, cx: &Context<Self>) -> AnyElement {
        let id = member.who.id.clone();
        let team = member.who.subject == Subject::Team;
        let selector = format!("new-project-member-{id}");
        let mut row = pick_row(SharedString::from(selector.clone()), palette)
            .debug_selector(move || selector.clone())
            .child(avatar(&member.who.name, team, palette))
            .child(name_with(
                member.who.name.clone().into(),
                (team && !member.who.detail.is_empty()).then(|| member.who.detail.clone().into()),
                palette,
            ));
        if member.who.org_admin {
            let org = self.who.org.clone();
            row = row.child(quiet_text(format!("Admin of {org}"), palette));
        } else {
            let remove = member.who.clone();
            row = row.child(role_button(&id, member.role, palette, cx)).child(
                remove_button(&id, palette)
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_member(remove.clone(), cx))),
            );
        }
        let mut block = v_flex().child(row);
        if self.role_menu.as_deref() == Some(id.as_str()) {
            block = block.children([MemberRole::Member, MemberRole::Admin].map(|role| {
                let id = id.clone();
                role_choice(&id, role, member.role == role, palette)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_role(&id, role, cx)))
            }));
        }
        block.into_any_element()
    }

    /// The checklist: its search, Everyone, teams and people with their boxes, and the foot.
    fn render_people_picker(&self, palette: Palette, cx: &Context<Self>) -> AnyElement {
        let query = self.search.read(cx).value().to_lowercase();
        let matches = |who: &&Candidate| {
            query.is_empty() || who.name.to_lowercase().contains(&query) || who.detail.to_lowercase().contains(&query)
        };
        let you = self.who.id.clone();
        let mut rows: Vec<AnyElement> = Vec::new();
        let everyone = format!("Everyone in {}", self.who.org);
        if let Some(people) = self.everyone_people()
            && !people.is_empty()
            && (query.is_empty() || everyone.to_lowercase().contains(&query))
        {
            rows.push(
                pick_row("new-project-candidate-everyone", palette)
                    .debug_selector(|| "new-project-candidate-everyone".into())
                    .cursor_pointer()
                    .child(checkbox(self.everyone.is_some(), true, palette))
                    .child(org_avatar(palette))
                    .child(div().flex_1().min_w(px(0.)).truncate().child(everyone))
                    .child(quiet_text(count(people.len(), "person", "people"), palette))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_everyone(cx)))
                    .into_any_element(),
            );
        }
        for (head, list) in [("Teams", &self.teams), ("People", &self.people)] {
            match list {
                Load::Loading => rows.push(note(format!("Reading {}…", head.to_lowercase()), palette)),
                Load::Failed(why) => rows.push(note(why.clone(), palette)),
                Load::Ready(list) => {
                    let found: Vec<&Candidate> = list
                        .iter()
                        .filter(matches)
                        .filter(|who| you.as_deref() != Some(who.id.as_str()))
                        .collect();
                    if found.is_empty() {
                        continue;
                    }
                    rows.push(
                        quiet_text(head, palette)
                            .px(px(8.))
                            .pt(px(6.))
                            .pb(px(2.))
                            .into_any_element(),
                    );
                    rows.extend(found.into_iter().map(|who| self.render_candidate(who, palette, cx)));
                }
            }
        }
        if rows.is_empty() {
            rows.push(note("No one matches.", palette));
        }
        picker_box(
            "new-project-people-picker",
            Input::new(&self.search).appearance(false).into_any_element(),
            rows,
            Some(self.render_picker_foot(palette, cx)),
            palette,
        )
        .into_any_element()
    }

    /// A team or a person with its box. A person Everyone holds is ticked and faint, with "in Everyone".
    fn render_candidate(&self, who: &Candidate, palette: Palette, cx: &Context<Self>) -> AnyElement {
        let team = who.subject == Subject::Team;
        let held = !team && self.everyone.is_some() && !who.org_admin;
        let pick = who.clone();
        let detail: SharedString = if held {
            "in Everyone".into()
        } else {
            who.detail.clone().into()
        };
        let selector = format!("new-project-candidate-{}", who.id);
        pick_row(SharedString::from(selector.clone()), palette)
            .debug_selector(move || selector.clone())
            .child(checkbox(held || self.picked_member(&who.id), !held, palette))
            .child(avatar(&who.name, team, palette))
            .child(div().flex_1().min_w(px(0.)).truncate().child(who.name.clone()))
            .child(quiet_text(detail, palette))
            .when(!held, |row| {
                row.cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_member(pick.clone(), cx)))
            })
            .into_any_element()
    }

    /// What is picked, then Clear and Done.
    fn render_picker_foot(&self, palette: Palette, cx: &Context<Self>) -> AnyElement {
        h_flex()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .debug_selector(|| "new-project-people-picked".into())
                    .child(self.picked_summary()),
            )
            .child(
                project_button("new-project-people-clear", "Clear", false, self.any_member(), palette)
                    .h(px(26.))
                    .text_size(px(12.))
                    .on_click(cx.listener(|this, _, _, cx| this.clear_members(cx))),
            )
            .child(
                project_button("new-project-people-done", "Done", true, true, palette)
                    .h(px(26.))
                    .text_size(px(12.))
                    .on_click(cx.listener(|this, _, _, cx| this.done_picking(cx))),
            )
            .into_any_element()
    }
}

/// The organization's mark, as a team's avatar with a building.
fn org_avatar(palette: Palette) -> Div {
    div()
        .flex_none()
        .size(px(20.))
        .rounded(px(6.))
        .bg(palette.selected)
        .flex()
        .items_center()
        .justify_center()
        .child(glyph(Lucide::Building2, palette.icon).size(px(12.)))
}

/// A row's role and its chevron; a press opens the role menu.
fn role_button(id: &str, role: MemberRole, palette: Palette, cx: &Context<NewProjectDialog>) -> Stateful<Div> {
    let menu = id.to_string();
    h_flex()
        .id(SharedString::from(format!("new-project-role-{id}")))
        .gap(px(4.))
        .px(px(6.))
        .h(px(24.))
        .rounded(px(6.))
        .cursor_pointer()
        .hover(|style| style.bg(palette.selected))
        .text_size(px(12.))
        .text_color(palette.secondary)
        .child(role.label())
        .child(glyph(Lucide::ChevronDown, palette.icon).size(px(12.)))
        .on_click(cx.listener(move |this, _, _, cx| this.toggle_role_menu(&menu, cx)))
}

fn remove_button(id: &str, palette: Palette) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("new-project-remove-{id}")))
        .cursor_pointer()
        .child(glyph(Lucide::X, palette.icon).size(px(12.)))
}

fn role_choice(id: &str, role: MemberRole, on: bool, palette: Palette) -> Stateful<Div> {
    pick_row(
        SharedString::from(format!("new-project-role-{id}-{}", role.as_str())),
        palette,
    )
    .cursor_pointer()
    .pl(px(38.))
    .child(checkbox(on, true, palette))
    .child(role.label())
}

fn note(text: impl Into<SharedString>, palette: Palette) -> AnyElement {
    quiet_text(text, palette).px(px(8.)).py(px(6.)).into_any_element()
}
