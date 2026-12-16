//! The session runner confirms removal before a row disappears.
use super::*;
use crate::workspace::code_dock::menu_box;
use gpui_kit::component::v_flex;
use nexus_desktop_ui::tokens;
use nexus_workbench::secret_files::{Active, Revoke};
use std::time::Duration;

#[derive(Default)]
pub(in crate::workspace) struct Menu {
    open: Option<(Option<String>, String)>,
    error: Option<String>,
    ticking: std::cell::Cell<bool>,
}

fn countdown(remaining: Duration) -> String {
    let secs = remaining.as_secs() + u64::from(remaining.subsec_nanos() != 0);
    match secs {
        0 => "Checking expiry…".into(),
        1..=59 => format!("{secs}s left"),
        _ => format!("{} min left", secs.div_ceil(60)),
    }
}

impl Menu {
    pub(super) fn render(
        &self,
        runner: Option<&crate::workspace::CodeRunner>,
        session: &CodeSession,
        p: Palette,
        cx: &mut Context<Workspace>,
    ) -> Option<AnyElement> {
        let rows = runner?.active_secrets(session.machine.as_deref(), &session.id);
        let next = rows.iter().map(|r| r.remaining).min()?;
        if !self.ticking.replace(true) {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let _ = this.update(cx, |this, cx| {
                    this.code_state.grants.ticking.set(false);
                    cx.notify();
                });
            })
            .detach();
        }
        let target = (session.machine.clone(), session.id.clone());
        let open = self.open.as_ref() == Some(&target);
        let check = target.clone();
        let count = rows.len();
        let tooltip = format!(
            "{count} active secret{} · Next expiry: {}",
            if count == 1 { "" } else { "s" },
            countdown(next)
        );
        let key = h_flex()
            .id("active-secrets")
            .size(px(28.))
            .justify_center()
            .cursor_pointer()
            .rounded(px(tokens::radius::CONTROL))
            .hover(|s| s.bg(p.hover))
            .when(open, |s| s.bg(p.selected))
            .child(glyph(Lucide::KeyRound, if open { p.foreground } else { p.icon }))
            .when(!open, |s| {
                s.tooltip(move |w, cx| Tooltip::new(tooltip.clone()).build(w, cx))
            })
            .menu_trigger(
                open,
                cx,
                move |this| this.code_state.grants.open.as_ref() == Some(&check),
                move |this, _, cx| {
                    let menu = &mut this.code_state.grants;
                    menu.open = (!open).then(|| target.clone());
                    menu.error = None;
                    cx.notify();
                },
            );
        let mut root = div().relative().flex_none().child(key);
        if open {
            let mut body = menu_box("grant-menu", tokens::menu::PERSON_WIDTH, p)
                .p(px(6.))
                .text_color(p.foreground)
                .text_size(px(13.))
                .line_height(px(18.))
                .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.code_state.grants.open = None;
                    cx.notify();
                }))
                .child(
                    h_flex()
                        .justify_between()
                        .pl(px(8.))
                        .h(px(tokens::ROW_HEIGHT))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child("Active secrets"))
                        .when(count > 1, |s| s.child(Self::revoke_button(session, &rows, p, cx))),
                );
            if let Some(error) = &self.error {
                body = body.child(div().px(px(8.)).child(error.clone()));
            }
            let mut list = div().id("grant-list").max_h(px(320.)).overflow_y_scroll();
            for row in &rows {
                let time = if row.removal_failed {
                    "Removal failed. Retry.".into()
                } else {
                    countdown(row.remaining)
                };
                list = list.child(
                    h_flex()
                        .justify_between()
                        .pl(px(8.))
                        .py(px(6.))
                        .child(
                            v_flex()
                                .min_w_0()
                                .child(div().truncate().font_family(tokens::CODE_FONT).child(row.name.clone()))
                                .child(div().text_size(px(12.)).text_color(p.muted).child(time)),
                        )
                        .child(Self::revoke_button(session, std::slice::from_ref(row), p, cx)),
                );
            }
            root = root.child(git_panel::popover(body.child(list), p));
        }
        Some(root.into_any_element())
    }

    fn revoke_button(
        session: &CodeSession,
        rows: &[Active],
        p: Palette,
        cx: &mut Context<Workspace>,
    ) -> impl IntoElement {
        let all = rows.len() > 1;
        let id = if all { "revoke-all" } else { rows[0].id.as_str() };
        let target = (session.machine.clone(), session.id.clone());
        let ids = rows.iter().map(|row| row.id.clone()).collect::<Vec<_>>();
        h_flex()
            .id(SharedString::from(id.to_owned()))
            .flex_none()
            .cursor_pointer()
            .rounded(px(tokens::radius::CONTROL))
            .px(px(8.))
            .h(px(28.))
            .text_size(px(12.))
            .text_color(p.foreground)
            .hover(|s| s.bg(p.hover))
            .child(if all { "Revoke all" } else { "Revoke" })
            .on_click(cx.listener(move |this, _, _, cx| {
                let Some(runner) = &this.runner else { return };
                let target = target.clone();
                let answer = runner.revoke_secrets(
                    target.0.as_deref(),
                    Revoke {
                        thread: target.1.clone(),
                        ids: ids.clone(),
                    },
                );
                cx.spawn(async move |this, cx| {
                    let result = answer
                        .await
                        .unwrap_or_else(|_| Err("Could not confirm removal.".into()));
                    let _ = this.update(cx, |this, cx| {
                        let menu = &mut this.code_state.grants;
                        if menu.open.as_ref() == Some(&target) {
                            menu.error = result.err();
                            cx.notify();
                        }
                    });
                })
                .detach();
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, countdown};
    #[test]
    fn rounds_up_until_the_last_minute() {
        assert_eq!(countdown(Duration::from_millis(60001)), "2 min left");
        assert_eq!(countdown(Duration::from_secs(60)), "1 min left");
        assert_eq!(countdown(Duration::from_millis(58400)), "59s left");
        assert_eq!(countdown(Duration::from_millis(1)), "1s left");
    }
}
