//! This computer's "Setup on this computer" (design `pag_i8xeH4ovaaSN`, boards TC2 and TC3): the script each new
//! session's worktree here runs before the agent starts. The project's own copy runs its saved script, else the Nexus
//! default for this computer (`nexus_workbench::default_setup::LOCAL_SCRIPT`), which the workbench resolves the same
//! way (`LocalSetup`). The default is never saved: "Use the Nexus default" clears the saved script. Edit opens the
//! script in place; Save keeps it for this computer only.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_workbench::default_setup::{LOCAL_SCRIPT, LocalSetup, PROJECT_ROOT};

use super::super::glyph;
use super::general::{section, section_head};
use super::setup_parts::{folder_of, tip, why};
use super::view::{note, primary_small, small_button};
use super::{PageEvent, ProjectPage};
use crate::palette::Palette;

/// The section's state: what was read for the folder, and the editor while open.
#[derive(Default)]
pub(super) struct HereSetup {
    /// The local project read, and its setup; None until read.
    pub read: Option<(String, LocalSetup)>,
    /// The local project being read.
    pub reading: Option<String>,
    pub editor: Option<Entity<TextareaState>>,
    pub saving: bool,
    pub error: Option<SharedString>,
}

/// The script box's label: the default's name and line, or the person's own.
pub(super) fn script_label(setup: &LocalSetup) -> (&'static str, Option<&'static str>) {
    match setup {
        LocalSetup::Saved(_) => ("Your script", None),
        LocalSetup::Default | LocalSetup::None => ("Nexus default", Some("Used until you change it")),
    }
}

/// What Save keeps: the typed script, or nothing when it is blank or the Nexus default as it is (the default is
/// never copied into the store, so it can change with Nexus).
pub(super) fn to_save(typed: &str) -> Option<String> {
    let typed = typed.trim();
    (!typed.is_empty() && typed != LOCAL_SCRIPT.trim()).then(|| typed.to_string())
}

/// The prompt of Write it in a session: read the repos and draft a setup script for this computer.
pub(super) fn write_prompt(project: &str, repos: &[String], current: &str) -> String {
    let folders = repos
        .iter()
        .map(|repo| format!("`{}` ({repo})", folder_of(repo)))
        .collect::<Vec<_>>()
        .join(", ");
    let folders = if folders.is_empty() {
        String::new()
    } else {
        format!(" Its repos are {folders}.")
    };
    format!(
        "Draft the setup script for this computer of the project {project}.{folders}\n\n\
         Read the repos and find what a fresh worktree of one of them needs before work starts here: dependencies, \
         generated files, and the untracked files it lacks, such as `.env` files.\n\n\
         Each session on this computer works in a new git worktree of one repo, without the untracked files of my \
         folder. The script runs in that worktree with `/bin/sh`, before the agent starts. `${PROJECT_ROOT}` is my \
         copy of the repo the worktree came from. It must never fail the session, so end it with `exit 0`.\n\n\
         The script that runs now:\n\n```sh\n{current}```\n\n\
         Give the whole script in one sh block, for me to save in Project settings › This computer › Setup on this \
         computer."
    )
}

impl ProjectPage {
    /// Read the saved script of local project `local`, the project's own copy here, off the UI thread.
    pub(super) fn read_here_setup(&mut self, local: String, cx: &mut Context<Self>) {
        let state = &mut self.here_setup;
        if state.reading.as_deref() == Some(local.as_str()) || state.read.as_ref().is_some_and(|(id, _)| *id == local) {
            return;
        }
        state.reading = Some(local.clone());
        let read = cx.background_spawn({
            let local = local.clone();
            async move {
                let store = crate::local_store::open()?.ok_or("The sessions' store isn't on this computer.")?;
                store.project_setup(&local).map_err(|error| error.to_string())
            }
        });
        cx.spawn(async move |this, cx| {
            let saved = read.await;
            let _ = this.update(cx, |this, cx| {
                let state = &mut this.here_setup;
                if state.reading.as_deref() != Some(local.as_str()) {
                    return;
                }
                state.reading = None;
                match saved {
                    // The tab shows only a Gateway project's own copy, which runs the default with no script.
                    Ok(saved) => state.read = Some((local, LocalSetup::of(saved, true))),
                    Err(error) => state.error = Some(error.into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn edit_here_setup(&mut self, script: String, window: &mut Window, cx: &mut Context<Self>) {
        let editor = cx.new(|cx| TextareaState::new(window, cx).auto_grow(6, 24).submit_on_enter(false));
        editor.update(cx, |state, cx| {
            state.set_value(script, window, cx);
            state.focus(window, cx);
        });
        self.here_setup.editor = Some(editor);
        self.here_setup.error = None;
        cx.notify();
    }

    /// Save `script` for the folder here; None clears it, so the Nexus default runs.
    fn save_here_setup(&mut self, script: Option<String>, cx: &mut Context<Self>) {
        let Some((local, _)) = self.here_setup.read.clone() else {
            return;
        };
        let projects = self
            .host
            .upgrade()
            .and_then(|workspace| Some(workspace.read(cx).runner.as_ref()?.projects()));
        let Some(projects) = projects else {
            self.here_setup.error = Some("Another Nexus app holds the sessions here, so this can't change now.".into());
            cx.notify();
            return;
        };
        self.here_setup.saving = true;
        self.here_setup.error = None;
        let answer = projects.set_setup(local.clone(), script.unwrap_or_default());
        cx.spawn(async move |this, cx| {
            let saved = answer.await.unwrap_or_else(|_| Err("The save stopped.".into()));
            let _ = this.update(cx, |this, cx| {
                let state = &mut this.here_setup;
                state.saving = false;
                match saved {
                    Ok(saved) => {
                        state.read = Some((local, LocalSetup::of(saved, true)));
                        state.editor = None;
                    }
                    Err(error) => state.error = Some(error.into()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// "Setup on this computer", for the project's own copy here (`local`).
    pub(super) fn render_here_setup(&self, local: &str, palette: Palette, cx: &mut Context<Self>) -> Div {
        let state = &self.here_setup;
        let setup = state
            .read
            .as_ref()
            .filter(|(id, _)| id == local)
            .map(|(_, setup)| setup);
        let errors = state.error.clone().map(|error| {
            div()
                .debug_selector(|| "project-here-setup-error".into())
                .mb(px(12.))
                .child(note(Lucide::X, error, palette))
        });
        if let Some(editor) = state.editor.clone() {
            return self.render_here_editor(editor, palette, cx).children(errors);
        }
        let Some(setup) = setup else {
            return section(
                section_head("Setup on this computer", None, None, palette),
                None,
                div().children(errors),
                palette,
            );
        };
        let current = setup.script().unwrap_or(LOCAL_SCRIPT).to_string();
        let edit = small_button(
            "project-here-setup-edit",
            Some(Lucide::Pencil),
            "Edit",
            false,
            !state.saving,
            palette,
        )
        .on_click(cx.listener({
            let current = current.clone();
            move |this, _, window, cx| this.edit_here_setup(current.clone(), window, cx)
        }));
        let name = self.name(cx);
        let repos: Vec<String> = self
            .project(cx)
            .map(|project| project.repos.into_iter().map(|repo| repo.full_name).collect())
            .unwrap_or_default();
        let prompt = write_prompt(&name, &repos, &current);
        let row = local.to_string();
        let write = small_button(
            "project-here-setup-write-session",
            Some(Lucide::MessageCircle),
            "Write it in a session",
            false,
            true,
            palette,
        )
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.emit(PageEvent::HereSession {
                local: row.clone(),
                prompt: prompt.clone(),
            })
        }));
        let (title, line) = script_label(setup);
        let body = v_flex()
            .child(why(
                "Each session here works in a new worktree of one repo, without your untracked files. This script \
                 prepares it before the agent starts. Your own folder stays as it is.",
                palette,
            ))
            .child(steps(palette))
            .child(div().mt(px(12.)).child(tip(
                "project-here-setup-tip",
                "Let an agent write it.",
                "In a new session here, it reads the repos and drafts a script for this computer.",
                write.into_any_element(),
                palette,
            )))
            .children(errors)
            .child(
                h_flex()
                    .debug_selector(move || format!("project-here-setup-label-{title}"))
                    .gap(px(8.))
                    .mt(px(4.))
                    .mb(px(8.))
                    .text_size(px(12.5))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.strong)
                            .child(title),
                    )
                    .children(line.map(|line| div().text_size(px(12.)).text_color(palette.faint).child(line))),
            )
            .child(script_box(&current, palette));
        section(
            section_head("Setup on this computer", None, Some(edit.into_any_element()), palette),
            None,
            body,
            palette,
        )
        .debug_selector(|| "project-here-setup".into())
    }

    fn render_here_editor(&self, editor: Entity<TextareaState>, palette: Palette, cx: &mut Context<Self>) -> Div {
        let saving = self.here_setup.saving;
        let typed = editor.clone();
        section(
            section_head(
                "Setup on this computer",
                Some("Only on this computer".into()),
                None,
                palette,
            ),
            None,
            v_flex()
                .child(why(
                    format!(
                        "Runs in each new worktree here before the agent starts. ${PROJECT_ROOT} is your copy of the \
                         repo."
                    ),
                    palette,
                ))
                .child(
                    div()
                        .id("project-here-setup-editor")
                        .debug_selector(|| "project-here-setup-editor".into())
                        .px(px(14.))
                        .py(px(12.))
                        .rounded(px(crate::tokens::radius::CONTROL))
                        .border_1()
                        .border_color(palette.icon)
                        .bg(palette.raised)
                        .font_family(crate::pages::ui::MONO)
                        .text_size(px(12.5))
                        .child(Textarea::new(&editor).appearance(false)),
                )
                .child(
                    h_flex()
                        .mt(px(12.))
                        .gap(px(8.))
                        .child(
                            primary_small("project-here-setup-save", None, "Save", !saving, palette).when(
                                !saving,
                                |save| {
                                    save.on_click(cx.listener(move |this, _, _, cx| {
                                        let script = to_save(&typed.read(cx).value());
                                        this.save_here_setup(script, cx)
                                    }))
                                },
                            ),
                        )
                        .child(
                            small_button("project-here-setup-cancel", None, "Cancel", true, true, palette).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.here_setup.editor = None;
                                    this.here_setup.error = None;
                                    cx.notify();
                                }),
                            ),
                        )
                        .child(div().flex_1())
                        .child(
                            small_button(
                                "project-here-setup-default",
                                None,
                                "Use the Nexus default",
                                true,
                                !saving,
                                palette,
                            )
                            .when(!saving, |reset| {
                                reset.on_click(cx.listener(|this, _, _, cx| this.save_here_setup(None, cx)))
                            }),
                        ),
                )
                .child(div().mt(px(12.)).child(note(
                    Lucide::Info,
                    "Applies to sessions you start from now on. Sessions already open keep their worktree.",
                    palette,
                ))),
            palette,
        )
    }
}

/// New worktree › Run the setup › The agent starts. The setup's own step is raised.
fn steps(palette: Palette) -> Div {
    let arrow = || {
        div()
            .flex()
            .items_center()
            .child(glyph(Lucide::ChevronRight, palette.icon).size(px(14.)))
    };
    let step = |n: &'static str, name: &'static str, line: &'static str, here: bool| {
        v_flex()
            .flex_1()
            .min_w(px(0.))
            .px(px(12.))
            .py(px(8.))
            .rounded(px(crate::tokens::radius::CONTROL))
            .border_1()
            .border_color(palette.border)
            .when(here, |step| step.bg(palette.raised))
            .child(div().text_size(px(11.5)).text_color(palette.faint).child(n))
            .child(div().text_size(px(13.)).text_color(palette.foreground).child(name))
            .child(div().text_size(px(11.5)).text_color(palette.faint).child(line))
    };
    h_flex()
        .debug_selector(|| "project-here-setup-steps".into())
        .items_stretch()
        .gap(px(8.))
        .child(step("1", "New worktree", "Of the repo you picked", false))
        .child(arrow())
        .child(step("2", "Run the setup", "In the worktree; your messages wait", true))
        .child(arrow())
        .child(step("3", "The agent starts", "Your message runs", false))
}

/// The script, read-only, comments faint.
fn script_box(script: &str, palette: Palette) -> Div {
    let lines = script.lines().map(|line| {
        let comment = line.trim_start().starts_with('#');
        div()
            .px(px(14.))
            .min_h(px(21.))
            .text_color(if comment { palette.faint } else { palette.foreground })
            .child(line.to_string())
    });
    v_flex()
        .debug_selector(|| "project-here-setup-script".into())
        .py(px(12.))
        .rounded(px(crate::tokens::radius::CONTROL))
        .border_1()
        .border_color(palette.border)
        .bg(palette.raised)
        .font_family(crate::pages::ui::MONO)
        .text_size(px(12.5))
        .line_height(px(21.))
        .overflow_hidden()
        .children(lines)
}

#[cfg(test)]
mod tests {
    use nexus_workbench::default_setup::{LOCAL_SCRIPT, LocalSetup};

    use super::{script_label, to_save, write_prompt};

    #[test]
    fn the_box_says_whether_the_default_or_your_script_runs() {
        assert_eq!(
            script_label(&LocalSetup::Default),
            ("Nexus default", Some("Used until you change it"))
        );
        assert_eq!(script_label(&LocalSetup::Saved("npm ci".into())), ("Your script", None));
    }

    #[test]
    fn saving_the_default_as_it_is_or_a_blank_keeps_the_default() {
        assert_eq!(to_save(LOCAL_SCRIPT), None);
        assert_eq!(to_save("  \n"), None);
        assert_eq!(to_save(" pnpm i \n"), Some("pnpm i".into()));
    }

    #[test]
    fn the_write_prompt_is_for_this_computer_and_carries_the_current_script() {
        let prompt = write_prompt("Shop", &["acme/web".into()], LOCAL_SCRIPT);
        assert!(prompt.contains("setup script for this computer of the project Shop"));
        assert!(prompt.contains("`web` (acme/web)"));
        assert!(prompt.contains(&format!("`${}`", nexus_workbench::default_setup::PROJECT_ROOT)));
        assert!(prompt.contains(LOCAL_SCRIPT));
        assert!(prompt.contains("Project settings › This computer"));
    }
}
