//! Who New project adds (design `pag_efI7bKnKBTc3`, M4-PEOPLE-2 and M4-PEOPLE-ALL): people and teams picked one by
//! one, or everyone in the organization at once, with one role. The picker stays open while the person picks; Done or
//! a press outside closes it, and Clear drops every pick. The creator is the first admin and never a pick.
//!
//! "Everyone" is the people the organization has now: the Gateway has no member that stands for the whole
//! organization, so each person gets their own member write and someone who joins later is not added.

use gpui_kit::Context;

use super::new_project::{Load, NewProjectDialog, Picker};
use crate::models::project_create::{Candidate, MemberPick, MemberRole, Subject};

impl NewProjectDialog {
    /// The people Everyone adds: the organization's, less the creator and its owners and admins (admins of every
    /// project already). None until the list is read.
    pub fn everyone_people(&self) -> Option<Vec<&Candidate>> {
        let Load::Ready(people) = &self.people else {
            return None;
        };
        let you = self.who.id.as_deref();
        Some(
            people
                .iter()
                .filter(|who| !who.org_admin && Some(who.id.as_str()) != you)
                .collect(),
        )
    }

    /// Pick everyone, or take Everyone off. Picking it drops the people picked one by one (Everyone holds them); teams
    /// stay.
    pub fn toggle_everyone(&mut self, cx: &mut Context<Self>) {
        if self.locked(cx) || self.everyone_people().is_none() {
            return;
        }
        if self.everyone.take().is_none() {
            self.everyone = Some(MemberRole::Member);
            self.members.retain(|member| member.who.subject == Subject::Team);
        }
        self.role_menu = None;
        cx.notify();
    }

    pub fn set_everyone_role(&mut self, role: MemberRole, cx: &mut Context<Self>) {
        if self.locked(cx) {
            return;
        }
        if let Some(everyone) = self.everyone.as_mut() {
            *everyone = role;
        }
        self.role_menu = None;
        cx.notify();
    }

    /// Clear: no one picked, the creator stays.
    pub fn clear_members(&mut self, cx: &mut Context<Self>) {
        if self.locked(cx) {
            return;
        }
        self.members.clear();
        self.everyone = None;
        self.role_menu = None;
        cx.notify();
    }

    /// Done: the picker closes with what was picked.
    pub fn done_picking(&mut self, cx: &mut Context<Self>) {
        self.close_picker(Picker::People, cx);
    }

    /// Whether anything is picked, for Clear.
    pub fn any_member(&self) -> bool {
        self.everyone.is_some() || !self.members.is_empty()
    }

    /// What is picked, in a few words: "Everyone and 1 team", "platform and 1 person", "2 people".
    pub fn picked_summary(&self) -> String {
        let teams: Vec<&MemberPick> = self
            .members
            .iter()
            .filter(|member| member.who.subject == Subject::Team)
            .collect();
        let people = self.members.len() - teams.len();
        let mut parts = Vec::new();
        if self.everyone.is_some() {
            parts.push("Everyone".to_string());
        }
        match teams.as_slice() {
            [] => {}
            [one] if self.everyone.is_none() => parts.push(one.who.name.clone()),
            many => parts.push(count(many.len(), "team", "teams")),
        }
        if people > 0 {
            parts.push(count(people, "person", "people"));
        }
        match parts.as_slice() {
            [] => "No one picked yet".into(),
            [one] => one.clone(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        }
    }

    /// The members Create sends: each pick, and with Everyone each of its people once, with Everyone's role.
    pub fn draft_members(&self) -> Vec<MemberPick> {
        let mut members = self.members.clone();
        if let (Some(role), Some(people)) = (self.everyone, self.everyone_people()) {
            for who in people {
                if !members.iter().any(|member| member.who.id == who.id) {
                    members.push(MemberPick { who: who.clone(), role });
                }
            }
        }
        members
    }
}

/// "1 person", "3 people".
pub(super) fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
