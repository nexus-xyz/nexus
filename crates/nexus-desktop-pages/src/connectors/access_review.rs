//! Separate the proposed scope from the current rule. Only Save can send the reviewed change.

use super::*;
use nexus_client::connectors as wire;

pub(super) struct AccessReview {
    before: Availability,
    after: Availability,
}

fn valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Validate the raw scope before the lenient display decoder can discard malformed teams.
pub(super) fn valid_rule(entry: &Value, rule: &Availability) -> bool {
    entry["name"].as_str() == Some(rule.name.as_str())
        && entry["availability"].as_str() == Some(rule.level.as_str())
        && match entry.get("teams") {
            Some(Value::Null) => rule.teams.is_empty(),
            Some(Value::Array(teams)) => {
                teams.len() == rule.teams.len() && rule.teams.iter().all(|team| valid_slug(team))
            }
            _ => false,
        }
}

/// Do not turn a malformed team list into organization-wide access.
pub(super) fn access_snapshot(answer: &Value) -> Result<Vec<Availability>, String> {
    let invalid = || "Could not verify connector access. Refresh before you edit it.".to_string();
    let entries = answer.get("connectors").and_then(Value::as_array).ok_or_else(invalid)?;
    let mut rules = parse_availability(answer);
    let mut seen = std::collections::HashSet::new();
    if rules.len() != entries.len()
        || entries
            .iter()
            .zip(&rules)
            .any(|(entry, rule)| !seen.insert(&rule.name) || !valid_rule(entry, rule))
    {
        return Err(invalid());
    }
    for rule in &mut rules {
        rule.teams.sort();
        rule.teams.dedup();
    }
    Ok(rules)
}

fn scope(rule: &Availability) -> String {
    if rule.level == "disabled" {
        "No access".into()
    } else if rule.teams.is_empty() {
        "All teams".into()
    } else {
        format!("Teams: {}", rule.teams.join(", "))
    }
}

impl ConnectorsPage {
    pub(super) fn may_review_access(&self) -> bool {
        self.side == Side::Org
            && matches!(self.me, Load::Ready(rights) if rights.manage)
            && self.busy.is_none()
            && self.refresh_errors.is_empty()
            && self.chat_editor.draft.is_none()
            && self.chat_editor.review.is_none()
            && self.ctx.gateway.current()
    }

    pub(super) fn review_access(&mut self, name: String, level: &'static str, cx: &mut Context<Self>) {
        if !self.may_review_access() || !LEVELS.iter().any(|(choice, _)| *choice == level) {
            return;
        }
        let Some(Load::Ready(rules)) = &self.availability else {
            return;
        };
        let Some(before) = rules.iter().find(|rule| rule.name == name) else {
            return;
        };
        let Load::Ready(catalog) = &self.catalog else { return };
        let Some(entry) = catalog.iter().find(|item| item.name == name) else {
            return;
        };
        if !entry.offered && level != "disabled" {
            return;
        }
        let mut teams = if before.level == "disabled" || level == "disabled" || !entry.offered {
            before.teams.clone()
        } else if let Some(input) = self.inputs.get(&format!("{name}|teams")) {
            let text = input.read(cx).value();
            let teams = team_list(&text);
            if (!text.trim().is_empty() && teams.is_empty()) || !teams.iter().all(|team| valid_slug(team)) {
                self.done(
                    &name,
                    Err("Enter team slugs separated by commas. Clear the field for all teams.".into()),
                );
                cx.notify();
                return;
            }
            teams
        } else {
            before.teams.clone()
        };
        teams.sort();
        if level == before.level && teams == before.teams {
            return;
        }
        let after = Availability {
            name,
            level: level.into(),
            teams,
            default: false,
            version: before.version.clone(),
        };
        self.access_review = Some(AccessReview {
            before: before.clone(),
            after,
        });
        cx.notify();
    }

    pub(super) fn save_access(&mut self, cx: &mut Context<Self>) {
        if !self.may_review_access() {
            return;
        }
        let Some(review) = self.access_review.take() else {
            return;
        };
        let revision = self.revision;
        self.busy = Some(format!("{}|availability", review.before.name));
        // An older Gateway sends no version, and a deleted team changes the rule but not its version: read it again.
        let request = self.ctx.gateway.query(wire::AVAILABILITY.into());
        fetch(cx, request, move |page, answer, cx| {
            page.busy = None;
            if page.revision != revision || !page.may_review_access() {
                return;
            }
            let current = answer.and_then(|answer| access_snapshot(&answer));
            if !current.is_ok_and(|rules| rules.contains(&review.before)) {
                page.inputs.remove(&format!("{}|teams", review.before.name));
                page.done(
                    &review.before.name,
                    Err("Cannot verify the original access. Refresh and review it again.".into()),
                );
                return;
            }
            page.set_availability(review.after, cx);
        });
        cx.notify();
    }

    pub(super) fn render_access_review(&self, palette: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let review = self.access_review.as_ref()?;
        let describe = |rule: &Availability| {
            let level = if rule.level == "enabled_for_all" {
                "Organization account"
            } else {
                level_label(&rule.level)
            };
            format!("{level} · {}", scope(rule))
        };
        Some(
            v_flex()
                .gap(px(8.))
                .mt(px(16.))
                .rounded(px(12.))
                .p(px(16.))
                .bg(palette.raised)
                .child(ui::label(
                    format!("Review access for {}", connector_name(&review.after.name)),
                    palette,
                ))
                .child(ui::note(format!("Now: {}", describe(&review.before)), palette))
                .child(ui::note(format!("After saving: {}", describe(&review.after)), palette))
                .child(ui::note(level_consequence(&review.after, &self.org_words()), palette))
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap(px(8.))
                        .child(ui::button("cancel-access", "Cancel", palette).on_click(cx.listener(
                            |page, _, window, cx| {
                                if let Some(review) = page.access_review.take()
                                    && let Some(input) = page.inputs.get(&format!("{}|teams", review.before.name))
                                {
                                    input.update(cx, |input, cx| {
                                        input.set_value(review.before.teams.join(", "), window, cx)
                                    });
                                }
                                cx.notify();
                            },
                        )))
                        .child(
                            ui::primary_button("save-access", "Save access", palette)
                                .on_click(cx.listener(|page, _, _, cx| page.save_access(cx))),
                        ),
                ),
        )
    }
}
