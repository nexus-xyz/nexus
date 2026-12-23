//! What a session's tool call rows do (`nexus_desktop_transcript::tool_call` draws them): a click opens the row,
//! Mod-click opens its file in the person's editor, a command the agent waits for has "Move to background"
//! (`tool-view.tsx`'s `MoveToBackground`, `wb_task_background`), and a folded diff opens in place or in Changes.

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_transcript::tool_input::text;
use nexus_desktop_transcript::{diff_fold, tool_call};
use serde_json::{Value, json};

use super::code_find::Part;
use super::{View, Workspace, glyph};
use crate::code::ToolCall;
use crate::palette::Palette;

/// Whether a running call is a command the agent can stop waiting for: a Bash call not already in the background.
pub(super) fn can_background(name: &str, call: &ToolCall) -> bool {
    name == "Bash"
        && call.output.is_none()
        && call.input.get("run_in_background").and_then(Value::as_bool) != Some(true)
}

/// The file a call acts on and the line to open it at, for Mod-click (the Nexus app's `FILE_KINDS`, `filePathOf` and
/// `lineOf`): a Read, Write or Edit names its file, and a Read opens at its offset. None for any other call.
pub(super) fn editor_target(name: &str, input: &Value) -> Option<(String, Option<u32>)> {
    if !matches!(name, "Read" | "Write" | "Edit" | "MultiEdit" | "NotebookEdit") {
        return None;
    }
    let path = [text(input, "file_path"), text(input, "notebook_path")]
        .into_iter()
        .find(|path| !path.is_empty())?;
    let line = (name == "Read")
        .then(|| input.get("offset").and_then(Value::as_u64))
        .flatten()
        .filter(|offset| *offset > 0)
        .and_then(|offset| u32::try_from(offset).ok());
    Some((path.to_string(), line))
}

/// "Move to background" under a command the agent waits for, dimmed while it moves.
fn background_button(ix: usize, moving: bool, palette: Palette) -> Stateful<Div> {
    h_flex()
        .id(("move-background", ix))
        .h(px(24.))
        .px(px(8.))
        .gap(px(4.))
        .rounded(px(6.))
        .bg(palette.hover)
        .text_size(px(12.))
        .text_color(if moving { palette.faint } else { palette.muted })
        .child(glyph(Lucide::ArrowDownToLine, palette.icon))
        .when(!moving, |button| {
            button.cursor_pointer().hover(|style| style.bg(palette.hover))
        })
        .child("Move to background")
}

impl Workspace {
    /// A call's row (not a failed one): click opens it to what it did; a command it waits for offers the background.
    pub(super) fn render_tool(
        &self,
        ix: usize,
        name: &str,
        summary: &str,
        call: &ToolCall,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let View::Code(view) = &self.view else {
            return div().into_any_element();
        };
        if let Some(handed) = call.output.as_ref().and_then(|output| output.handoff.as_ref()) {
            return self.render_handoff(ix, handed, palette, cx);
        }
        // A subsession it started: its card, not the call's row.
        if let Some(child) = call.output.as_ref().and_then(|output| output.subsession.as_ref()) {
            return super::subsession_card::render(self, ix, child, palette, cx);
        }
        let open = view.open_tools.contains(&call.id);
        let hovered = view.hovered_tool.as_ref() == Some(&call.id);
        let running = self.code_running();
        let background =
            can_background(name, call) && running && self.code_session().is_some_and(|session| session.background);
        let moving = view.moving.contains(&call.id);
        let failed = view
            .row_error
            .as_ref()
            .filter(|(id, _)| *id == call.id)
            .map(|(_, error)| error.clone());
        let (call_id, hover_id, all_id, back_id) = (call.id.clone(), call.id.clone(), call.id.clone(), call.id.clone());
        let target = editor_target(name, &call.input);
        let output = call.output.as_ref().filter(|_| open);
        let row = tool_call::CallRow {
            ix,
            name,
            summary,
            call,
            running: running && call.output.is_none(),
            open,
            hovered,
            all: view.all_output.contains(&call.id),
            shown_diffs: &view.shown_diffs,
            // Find's marks, where the lines it shows draw them.
            marks: output.map_or_else(Vec::new, |output| {
                view.find_marks_in(ix, Part::ToolOutput, &output.text)
            }),
            under: background
                .then(|| {
                    background_button(ix, moving, palette)
                        .when(!moving, |button| {
                            button.on_click(
                                cx.listener(move |this, _, _, cx| this.move_to_background(back_id.clone(), cx)),
                            )
                        })
                        .into_any_element()
                })
                .map(|button| h_flex().pt(px(4.)).pl(px(22.)).child(button).into_any_element())
                .into_iter()
                .chain(failed.map(|error| {
                    div()
                        .pt(px(4.))
                        .pl(px(28.))
                        .text_size(px(12.))
                        .text_color(palette.destructive)
                        .child(error)
                        .into_any_element()
                }))
                .collect(),
        };
        let (this, changes) = (cx.weak_entity(), cx.weak_entity());
        let clicks = tool_call::Clicks {
            hover: Box::new(cx.listener(move |this, hovered: &bool, _, cx| {
                if let View::Code(view) = &mut this.view {
                    let was = view.hovered_tool.as_ref() == Some(&hover_id);
                    if *hovered && !was {
                        view.hovered_tool = Some(hover_id.clone());
                    } else if !*hovered && was {
                        view.hovered_tool = None;
                    } else {
                        return;
                    }
                    cx.notify();
                }
            })),
            row: Box::new(cx.listener(move |this, event: &ClickEvent, _, cx| {
                // Cmd-click (Ctrl off a Mac) on a file's row opens the file in the person's editor, as in the Nexus app.
                if event.modifiers().secondary(cx)
                    && let Some((path, line)) = target.clone()
                {
                    let call = call_id.clone();
                    this.emit_code_view(super::code_view::CodeViewEvent::OpenFile { call, path, line }, cx);
                    return;
                }
                if let View::Code(view) = &mut this.view {
                    if !view.open_tools.remove(&call_id) {
                        view.open_tools.insert(call_id.clone());
                    }
                    view.list.remeasure_items(ix..ix + 1);
                    cx.notify();
                }
            })),
            show_all: Box::new(cx.listener(move |this, _, _, cx| {
                if let View::Code(view) = &mut this.view {
                    view.all_output.insert(all_id.clone());
                    view.list.remeasure_items(ix..ix + 1);
                    cx.notify();
                }
            })),
            diff: Rc::new(move |key, action, _, cx| {
                // The window may be closing: then there is no diff to open.
                this.update(cx, |this, cx| {
                    if let View::Code(view) = &mut this.view {
                        diff_fold::apply(&mut view.shown_diffs, key, action);
                        view.list.remeasure_items(ix..ix + 1);
                        cx.notify();
                    }
                })
                .ok();
            }),
            changes: Some(Rc::new(move |path, window, cx| {
                let target = super::side_pane::navigation::Target::Changes(path.to_string());
                changes
                    .update(cx, |this, cx| this.show_workbench_target(target, false, window, cx))
                    .ok();
            })),
        };
        tool_call::call_row(row, clicks, palette)
    }

    /// Tell the agent to stop waiting for command `id` (`wb_task_background`); it runs on as a background task.
    fn move_to_background(&mut self, id: String, cx: &mut Context<Self>) {
        let View::Code(view) = &mut self.view else {
            return;
        };
        let thread = view.id.clone();
        if !view.moving.insert(id.clone()) {
            return;
        }
        view.row_error = None;
        let Some(runs) = self.runs(&thread) else {
            return;
        };
        let read = runs.call("wb_task_background", json!({ "threadId": thread, "toolUseId": id }));
        cx.spawn(async move |this, cx| {
            let answer = read
                .await
                .unwrap_or_else(|_| Err("The command's answer was lost.".into()));
            let _ = this.update(cx, |this, cx| {
                if let View::Code(view) = &mut this.view
                    && view.id == thread
                {
                    view.moving.remove(&id);
                    let error = match answer {
                        Ok(value) if value == Value::Bool(false) || value["backgrounded"] == false => {
                            Some("The agent did not move it to the background.".to_string())
                        }
                        Ok(_) => None,
                        Err(error) => Some(error),
                    };
                    view.row_error = error.map(|error| (id, error));
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Open `path` in the saved editor at `line`, in the session's folder (the Nexus app's `useOpenFile`). A session on
    /// another machine has no folder here; the reason shows under call `id`'s row.
    pub(super) fn open_tool_file(&mut self, id: String, path: String, line: Option<u32>, cx: &mut Context<Self>) {
        let View::Code(view) = &mut self.view else {
            return;
        };
        view.row_error = None;
        let thread = view.id.clone();
        // The Files preview's folder (`side_pane.rs`'s `scope_folder`): it also reads a session the local background
        // service runs. A server's session has no folder here.
        let folder = if crate::machines::get().machine_of(&thread).is_some() {
            Err("Open in editor is available for sessions on this computer.".to_string())
        } else {
            self.code
                .as_ref()
                .ok_or_else(|| "Code is not ready.".to_string())
                .and_then(|code| code.folder(&thread))
                .map(|folder| folder.path)
        };
        let open = cx.background_executor().spawn(async move {
            let folder = folder?;
            crate::editor_choice::open_file(&folder, &path, line)
        });
        cx.spawn(async move |this, cx| {
            let result = open.await;
            let _ = this.update(cx, |this, cx| {
                if let View::Code(view) = &mut this.view
                    && view.id == thread
                {
                    view.row_error = result.err().map(|error| (id, error));
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::can_background;
    use crate::code::{ToolCall, ToolOutput};
    use serde_json::json;

    #[test]
    fn only_a_running_foreground_command_moves_to_the_background() {
        let call = |input: serde_json::Value, done: bool| ToolCall {
            id: "c".into(),
            input,
            output: done.then(ToolOutput::default),
        };
        assert!(can_background("Bash", &call(json!({ "command": "npm test" }), false)));
        assert!(!can_background("Bash", &call(json!({ "command": "npm test" }), true)));
        assert!(!can_background(
            "Bash",
            &call(json!({ "command": "npm run dev", "run_in_background": true }), false)
        ));
        assert!(!can_background("Read", &call(json!({ "file_path": "/a" }), false)));
    }
}
