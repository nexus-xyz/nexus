//! Antigravity's read-only Nexus MCP allow list (Settings › Agents › Antigravity): inspects
//! `~/.gemini/config/config.json` (`userSettings.globalPermissionGrants`), previews the exact
//! `mcp(nexus/...)` rules that will be added, and writes or removes them on confirmation.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_client::local_agents::antigravity_permissions::{self, AllowlistStatus};

use super::super::desktop_app::{off_thread, tilde};
use super::super::{palette, ui};
use crate::palette::Palette;

/// Every free, read-only tool exposed by Nexus's built-in `nexus` MCP server, formatted as an Antigravity
/// `mcp(nexus/<tool>)` permission rule, sorted and deduplicated.
/// Excludes `ask` because it spends model budget and can create chat sessions.
pub(super) fn nexus_read_only_rules() -> Vec<String> {
    let mut names = BTreeSet::new();
    for tool in nexus_client::mcp::tools() {
        if tool.is_read_only() {
            names.insert(tool.name);
        }
    }
    for def in nexus_agent_memory::tools::definitions() {
        if def["annotations"]["readOnlyHint"] == true
            && let Some(name) = def["name"].as_str()
        {
            names.insert(name.to_string());
        }
    }
    names.into_iter().map(|name| format!("mcp(nexus/{name})")).collect()
}

fn non_empty_env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn config_path() -> Result<PathBuf, String> {
    let home = if cfg!(windows) {
        non_empty_env("USERPROFILE").or_else(|| non_empty_env("HOME"))
    } else {
        non_empty_env("HOME").or_else(|| non_empty_env("USERPROFILE"))
    }
    .ok_or_else(|| "Could not find your home directory.".to_string())?;
    Ok(nexus_client::local_agents::antigravity_config(Path::new(&home)))
}

pub(super) struct ReadPermissions {
    rules: Vec<String>,
    status: Option<AllowlistStatus>,
    preview_open: bool,
    confirm_remove: bool,
    loading: bool,
    saving: bool,
    /// Monotonic request counter: drops out-of-order async results from earlier refreshes or writes.
    revision: u64,
    read_error: Option<SharedString>,
    write_error: Option<SharedString>,
}

impl ReadPermissions {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            rules: nexus_read_only_rules(),
            status: None,
            preview_open: false,
            confirm_remove: false,
            loading: false,
            saving: false,
            revision: 0,
            read_error: None,
            write_error: None,
        };
        this.start_refresh(false, cx);
        this
    }

    /// Re-reads `~/.gemini/config/config.json` off the UI thread.
    /// Keeps any visible write error intact when triggered by background focus events.
    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.start_refresh(false, cx);
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.write_error = None;
        self.start_refresh(true, cx);
    }

    fn start_refresh(&mut self, explicit: bool, cx: &mut Context<Self>) {
        if self.saving || (explicit && self.loading) {
            return;
        }
        self.revision += 1;
        let rev = self.revision;
        self.loading = true;
        if explicit {
            self.read_error = None;
            cx.notify();
        }
        let rules = self.rules.clone();
        off_thread(
            cx,
            move || config_path().and_then(|path| antigravity_permissions::inspect(&path, &rules)),
            move |this: &mut ReadPermissions, result, _| {
                if rev != this.revision {
                    return;
                }
                this.loading = false;
                match result {
                    Ok(status) => {
                        this.status = Some(status);
                        this.read_error = None;
                    }
                    Err(error) => {
                        this.status = None;
                        this.read_error = Some(error.into());
                    }
                }
            },
        );
    }

    fn toggle_preview(&mut self, cx: &mut Context<Self>) {
        self.preview_open = !self.preview_open;
        self.confirm_remove = false;
        self.write_error = None;
        cx.notify();
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        self.revision += 1;
        let rev = self.revision;
        self.loading = false;
        self.saving = true;
        self.confirm_remove = false;
        self.read_error = None;
        self.write_error = None;
        let rules = self.rules.clone();
        off_thread(
            cx,
            move || config_path().and_then(|path| antigravity_permissions::add(&path, &rules)),
            move |this: &mut ReadPermissions, result, _| {
                if rev != this.revision {
                    return;
                }
                this.saving = false;
                match result {
                    Ok(status) => {
                        this.status = Some(status);
                        this.preview_open = false;
                    }
                    Err(error) => this.write_error = Some(error.into()),
                }
            },
        );
        cx.notify();
    }

    fn request_remove(&mut self, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        if !self.confirm_remove {
            self.confirm_remove = true;
            cx.notify();
            return;
        }
        self.revision += 1;
        let rev = self.revision;
        self.loading = false;
        self.saving = true;
        self.confirm_remove = false;
        self.read_error = None;
        self.write_error = None;
        let rules = self.rules.clone();
        off_thread(
            cx,
            move || config_path().and_then(|path| antigravity_permissions::remove(&path, &rules)),
            move |this: &mut ReadPermissions, result, _| {
                if rev != this.revision {
                    return;
                }
                this.saving = false;
                match result {
                    Ok(status) => {
                        this.status = Some(status);
                        this.preview_open = false;
                    }
                    Err(error) => this.write_error = Some(error.into()),
                }
            },
        );
        cx.notify();
    }

    fn active_error(&self) -> Option<SharedString> {
        self.write_error.clone().or_else(|| self.read_error.clone())
    }

    fn detail(&self) -> String {
        let Some(status) = &self.status else {
            return if self.loading {
                "Checking ~/.gemini/config/config.json…".to_string()
            } else {
                "Allow Antigravity to run read-only Nexus MCP tools without asking.".to_string()
            };
        };
        let path = tilde(&status.path.to_string_lossy());
        if !status.overridden_by.is_empty() {
            let blockers = status.overridden_by.join(", ");
            format!("Overridden by ask/deny rules in {path}: {blockers}.")
        } else if status.all_allowed() {
            if let Some(wildcard) = &status.covered_by {
                format!("Covered by {wildcard} in {path}. Applies to new Antigravity sessions.")
            } else {
                format!(
                    "All {} read-only Nexus tools are allowed in {path}. Applies to new Antigravity sessions.",
                    self.rules.len()
                )
            }
        } else if !status.present.is_empty() {
            format!(
                "{} of {} read-only Nexus tools still ask for approval.",
                status.missing.len(),
                self.rules.len()
            )
        } else {
            "Allow Antigravity to run read-only Nexus MCP tools (shared memory, connectors, pages) without asking."
                .to_string()
        }
    }

    fn control(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        if self.saving {
            return ui::disabled_button("agents-antigravity-reads-saving", "Saving…", palette).into_any_element();
        }
        let Some(status) = &self.status else {
            if self.loading {
                return ui::disabled_button("agents-antigravity-reads-loading", "Checking…", palette)
                    .into_any_element();
            }
            return ui::button("agents-antigravity-reads-retry", "Retry", palette)
                .on_click(cx.listener(|this, _, _, cx| this.retry(cx)))
                .into_any_element();
        };
        let toggle_label = if self.preview_open {
            "Hide"
        } else if status.missing.is_empty() {
            "View"
        } else {
            "Allow reads"
        };
        if status.all_allowed() {
            return h_flex()
                .gap(px(8.))
                .items_center()
                .child(ui::status("Allowed", Palette::success(), palette))
                .child(
                    ui::ghost_button("agents-antigravity-reads-toggle", toggle_label, palette)
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_preview(cx))),
                )
                .into_any_element();
        }
        if !status.overridden_by.is_empty() && status.missing.is_empty() {
            return h_flex()
                .gap(px(8.))
                .items_center()
                .child(ui::status("Overridden", palette.warning, palette))
                .child(
                    ui::ghost_button("agents-antigravity-reads-toggle", toggle_label, palette)
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_preview(cx))),
                )
                .into_any_element();
        }
        if self.preview_open {
            ui::ghost_button("agents-antigravity-reads-toggle", toggle_label, palette)
                .on_click(cx.listener(|this, _, _, cx| this.toggle_preview(cx)))
                .into_any_element()
        } else {
            ui::button("agents-antigravity-reads-toggle", toggle_label, palette)
                .on_click(cx.listener(|this, _, _, cx| this.toggle_preview(cx)))
                .into_any_element()
        }
    }

    fn preview(&self, status: &AllowlistStatus, palette: Palette, cx: &mut Context<Self>) -> Div {
        let path = tilde(&status.path.to_string_lossy());
        let adding = !status.missing.is_empty();
        let shown_rules: &[String] = if adding { &status.missing } else { &self.rules };
        let heading = if adding {
            let count = status.missing.len();
            let noun = if count == 1 { "entry" } else { "entries" };
            let mut text = format!("Adds {count} {noun} to userSettings.globalPermissionGrants.allow in {path}:");
            if !status.present.is_empty() {
                text.push_str(&format!(" ({} already present)", status.present.len()));
            }
            text
        } else if let Some(wildcard) = &status.covered_by {
            if !status.present.is_empty() {
                format!(
                    "Covered by {wildcard} ({} verbatim entries also saved) in {path}. Read-only Nexus tools ({}):",
                    status.present.len(),
                    self.rules.len()
                )
            } else {
                format!(
                    "Covered by {wildcard} in {path}. Read-only Nexus tools ({}):",
                    self.rules.len()
                )
            }
        } else {
            format!(
                "{} entries in userSettings.globalPermissionGrants.allow in {path}:",
                status.present.len()
            )
        };

        let override_note = (!status.overridden_by.is_empty()).then(|| {
            div()
                .w_full()
                .min_w(px(0.))
                .text_size(px(11.5))
                .text_color(palette.warning)
                .child(format!(
                    "Ask/deny rules take precedence over allow: {}. Edit or remove them in Antigravity (/permissions).",
                    status.overridden_by.join(", ")
                ))
        });

        let list = v_flex()
            .id("agents-antigravity-reads-list")
            .w_full()
            .min_w(px(0.))
            .max_h(px(180.))
            .overflow_y_scroll()
            .gap(px(2.))
            .font_family(ui::MONO)
            .text_size(px(11.5))
            .line_height(px(17.))
            .text_color(palette.muted)
            .children(shown_rules.iter().map(|rule| div().min_w(px(0.)).child(rule.clone())));

        let actions: Option<AnyElement> = if adding {
            let count = status.missing.len();
            let apply_label = if count == 1 {
                "Add 1 rule".to_string()
            } else {
                format!("Add {count} rules")
            };
            Some(
                h_flex()
                    .gap(px(8.))
                    .child(
                        ui::ghost_button("agents-antigravity-reads-cancel", "Cancel", palette)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_preview(cx))),
                    )
                    .child(
                        ui::primary_button("agents-antigravity-reads-apply", apply_label, palette)
                            .on_click(cx.listener(|this, _, _, cx| this.apply(cx))),
                    )
                    .into_any_element(),
            )
        } else if !status.present.is_empty() {
            let label = if self.confirm_remove {
                "Confirm remove"
            } else {
                "Remove rules"
            };
            Some(
                ui::danger_button("agents-antigravity-reads-remove", label, palette)
                    .on_click(cx.listener(|this, _, _, cx| this.request_remove(cx)))
                    .into_any_element(),
            )
        } else {
            None
        };

        let footer_note = if adding {
            "Saved to Antigravity's global config. Applies to new agy sessions with a server named nexus. Write tools and ask still prompt."
        } else if !status.present.is_empty() {
            "Removes only these Nexus rules. Other rules in config.json stay."
        } else {
            "Wildcard rules are managed in Antigravity (/permissions)."
        };

        div().w_full().min_w(px(0.)).px(px(16.)).pb(px(12.)).child(
            v_flex()
                .w_full()
                .min_w(px(0.))
                .p(px(12.))
                .gap(px(8.))
                .rounded(px(8.))
                .bg(ui::inset(palette))
                .border_1()
                .border_color(palette.border)
                .child(
                    div()
                        .w_full()
                        .min_w(px(0.))
                        .text_size(px(12.))
                        .text_color(palette.foreground)
                        .child(heading),
                )
                .children(override_note)
                .child(list)
                .child(
                    h_flex()
                        .flex_wrap()
                        .justify_between()
                        .items_center()
                        .gap(px(8.))
                        .pt(px(8.))
                        .border_t_1()
                        .border_color(palette.border)
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(160.))
                                .text_size(px(11.5))
                                .text_color(palette.faint)
                                .child(footer_note),
                        )
                        .when_some(actions, |row, actions| row.child(actions)),
                ),
        )
    }
}

impl Render for ReadPermissions {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette(cx);
        let control = self.control(palette, cx);
        let preview = if self.preview_open {
            self.status.as_ref().map(|status| self.preview(status, palette, cx))
        } else {
            None
        };
        v_flex()
            .w_full()
            .min_w(px(0.))
            .child(ui::setting_row(
                "Read-only Nexus tools",
                self.detail(),
                control,
                palette,
            ))
            .children(preview)
            .children(
                self.active_error()
                    .map(|error| ui::error_line(error, palette).px(px(16.)).pb(px(10.))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use serde_json::{Value, json};

    #[test]
    fn read_only_rules_match_builtin_tools_list_excluding_ask() {
        let tools = nexus_client::mcp::tools();
        let local: Vec<nexus_client::mcp::LocalTool<'_>> = nexus_agent_memory::tools::definitions()
            .into_iter()
            .map(|def| nexus_client::mcp::LocalTool {
                name: def["name"].as_str().expect("name").to_string(),
                description: String::new(),
                input_schema: json!({}),
                read_only: def["annotations"]["readOnlyHint"] == true,
                call: Box::new(|_| json!({})),
            })
            .collect();
        let send = |_: nexus_client::Method, _: &str, _: Vec<(String, String)>, _: Option<Value>| Ok(json!({}));
        let reply = nexus_client::mcp::handle_with(
            &tools,
            &local,
            "test",
            &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
            &send,
        )
        .expect("tools/list reply");

        let mut expected: Vec<String> = reply["result"]["tools"]
            .as_array()
            .expect("tools array")
            .iter()
            .filter(|tool| tool["annotations"]["readOnlyHint"] == true)
            .filter_map(|tool| tool["name"].as_str())
            .filter(|name| *name != nexus_client::mcp_ask::NAME)
            .map(|name| format!("mcp(nexus/{name})"))
            .collect();
        expected.sort();
        expected.dedup();

        let rules = nexus_read_only_rules();
        assert_eq!(rules, expected);
        assert!(rules.contains(&"mcp(nexus/recall)".to_string()));
        assert!(rules.contains(&"mcp(nexus/readConnector)".to_string()));
        assert!(!rules.contains(&"mcp(nexus/ask)".to_string()));
        assert!(!rules.contains(&"mcp(nexus/remember)".to_string()));
        assert!(!rules.contains(&"mcp(nexus/forget)".to_string()));
        assert!(!rules.contains(&"mcp(nexus/createPage)".to_string()));
        assert!(!rules.contains(&"mcp(nexus/writeConnector)".to_string()));
    }
}
