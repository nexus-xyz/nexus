//! A compact view of the latest turn, sharing the session’s composer and draft.
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::Textarea;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_sessions::code::Block;

use super::composer::{
    ComposerEvent, composer_line, composer_line_input, composer_line_tools, composer_shell, send_circle,
};
use super::{View, Workspace, glyph};
use crate::code::Status;
use crate::i18n::tr;
use crate::palette::Palette;
use nexus_workbench::event::TurnStatus;

struct FloatingChat {
    source: WeakEntity<Workspace>,
    main: AnyWindowHandle,
    _composer: Subscription,
    _updates: Subscription,
    _closed: Subscription,
}

/// File chips in the floating transcript belong to the full session window.
pub(super) fn owner(window: &Window, cx: &App) -> Option<AnyWindowHandle> {
    Some(window.root::<FloatingChat>()??.read(cx).main)
}

pub(super) fn open(window: &mut Window, cx: &mut Context<Workspace>) {
    let main = window.window_handle();
    let source = cx.entity();
    cx.notify();
    cx.defer(move |cx| {
        if let Err(error) = show(main, &source, cx) {
            log::warn!("Could not open floating chat: {error}");
            return;
        }
        let _ = main.update(cx, |_, window, _| window.minimize_window());
    });
}

pub(super) fn show(main: AnyWindowHandle, source: &Entity<Workspace>, cx: &mut App) -> anyhow::Result<AnyWindowHandle> {
    if let Some(existing) = cx.windows().into_iter().find(|handle| {
        handle
            .downcast::<FloatingChat>()
            .and_then(|chat| chat.read(cx).ok())
            .is_some_and(|chat| chat.main == main)
    }) {
        existing.update(cx, |_, window, _| window.activate_window())?;
        return Ok(existing);
    }
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(size(px(350.), px(168.)), cx)),
        window_min_size: Some(size(px(280.), px(100.))),
        titlebar: None,
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some(crate::app_id::get()),
        is_minimizable: false,
        ..Default::default()
    };
    let transcript = source.read(cx).code_state.transcript.clone();
    let composer = source.read(cx).composer.model.clone();
    let opened = cx.open_window(options, |window, cx| {
        crate::panel::float_activity(window);
        cx.new(|cx| FloatingChat {
            source: source.downgrade(),
            main,
            _composer: cx.observe(&composer, |_, _, cx| cx.notify()),
            _closed: cx.observe_release_in(source, window, |_, _, window, _| window.remove_window()),
            _updates: cx.observe(&transcript, |_, _, cx| cx.notify()),
        })
    });
    Ok(opened?.into())
}

#[derive(Default, Debug, PartialEq)]
struct Preview<'a> {
    message: Option<&'a str>,
    action: Option<&'a str>,
    outcome: Option<TurnStatus>,
}

// Never carry an earlier answer or completion mark across a new prompt.
fn preview(blocks: &[Block]) -> Preview<'_> {
    let mut result = Preview::default();
    for block in blocks.iter().rev() {
        match block {
            Block::User { .. } => break,
            Block::Turn { status, .. } if result == Preview::default() => result.outcome = Some(*status),
            Block::Turn { .. } => break,
            Block::Text(text) | Block::Error(text, _) if !text.trim().is_empty() => {
                result.message = Some(text.trim());
                break;
            }
            Block::Approval {
                summary, answer: None, ..
            } => {
                result.message = Some(summary.trim());
                break;
            }
            Block::Tool { summary, .. }
                if result.outcome.is_none() && result.action.is_none() && !summary.trim().is_empty() =>
            {
                result.action = Some(summary.trim());
            }
            _ => {}
        }
    }
    result
}

fn state(status: Status, interrupted: bool, outcome: Option<TurnStatus>) -> (&'static str, Lucide) {
    match status {
        Status::Running | Status::Background | Status::BackgroundUnread => ("Working", Lucide::LoaderCircle),
        Status::NeedsYou => ("Needs you", Lucide::CircleAlert),
        Status::Failed => ("Failed", Lucide::CircleAlert),
        Status::Scheduled | Status::ScheduledUnread => ("Scheduled", Lucide::Clock),
        Status::Idle if interrupted || outcome == Some(TurnStatus::Interrupted) => ("Stopped", Lucide::Square),
        Status::Idle => match outcome {
            Some(TurnStatus::Completed) => ("Done", Lucide::Check),
            Some(TurnStatus::Error) => ("Failed", Lucide::CircleAlert),
            _ => ("Idle", Lucide::Circle),
        },
    }
}

impl Render for FloatingChat {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(source) = self.source.upgrade() else {
            window.remove_window();
            return div().into_any_element();
        };
        let palette = Palette::for_choice(source.read(cx).theme, window.appearance());
        let files = source.update(cx, |workspace, cx| workspace.file_chips(palette, cx));
        let workspace = source.read(cx);
        let mut header = h_flex().gap(px(7.)).text_size(px(12.)).text_color(palette.secondary);
        let mut content = v_flex().gap(px(6.)).w_full();
        if let View::Code(view) = &workspace.view
            && let Some(session) = workspace.session_by_id(&view.id)
        {
            let latest = preview(&view.blocks);
            let (label, icon) = state(session.status, session.interrupted, latest.outcome);
            let mark = glyph(icon, palette.foreground).size(px(14.));
            let status = if matches!(icon, Lucide::LoaderCircle) {
                mark.with_animation(
                    "floating-working",
                    Animation::new(std::time::Duration::from_secs(1))
                        .repeat()
                        .with_max_fps(crate::motion::LOOP_FPS),
                    |icon, delta| icon.transform(Transformation::rotate(percentage(delta))),
                )
                .into_any_element()
            } else {
                mark.into_any_element()
            };
            header = header
                .child(super::model_menu::maker_mark(
                    super::new_code::agent_maker(session.agent),
                    16.,
                    palette,
                ))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(crate::agents::ui(session.agent).short_name()),
                )
                .child(status)
                .child(tr(label));
            if let Some(message) = latest.message {
                let markdown = crate::external_link::message_markdown(
                    "floating-answer",
                    crate::ui::short_links::short_links(message).into(),
                )
                .selectable(true)
                .selection_format(gpui_kit::component::text::SelectionFormat::Plain);
                let markdown = match files {
                    Some(files) => markdown.plugin(files),
                    None => markdown,
                };
                content = content.child(
                    div()
                        .id("floating-transcript")
                        .w_full()
                        .max_h(px(176.))
                        .overflow_y_scroll()
                        .text_size(px(14.))
                        .line_height(px(22.))
                        .child(crate::ui::prose::prose(markdown, palette)),
                );
            } else {
                content = content.child(div().truncate().child(session.title.clone()));
            }
            if let Some(action) = latest.action {
                content = content.child(
                    div()
                        .text_size(px(12.))
                        .text_color(palette.muted)
                        .truncate()
                        .child(action.to_owned()),
                );
            }
            let composer = &workspace.composer;
            let enabled = workspace.composer_send_enabled(cx);
            let send = send_circle("floating-send", enabled, palette).when(enabled, |button| {
                button.on_click(composer.ask(ComposerEvent::Send { now: false }))
            });
            let input = composer_line_input(Textarea::new(&composer.text).appearance(false)).max_h(px(110.));
            content = content.child(
                composer_shell(false, palette)
                    .border_color(palette.border)
                    .child(composer_line().child(input).child(composer_line_tools().child(send))),
            );
            if let Some(note) = composer.state(cx).note.clone() {
                content = content.child(super::composer::composer_note_line(note, None::<Div>, palette));
            }
        } else {
            header = header.child(div().flex_1().child(tr("Open a session to see its messages.")));
        }
        let expand = div()
            .id("restore-session")
            .cursor_pointer()
            .p(px(5.))
            .rounded(px(6.))
            .hover(|s| s.bg(palette.hover))
            .child(glyph(Lucide::Maximize2, palette.icon).size(px(14.)))
            .on_click(cx.listener(|this, _, window, cx| {
                let _ = this.main.update(cx, |_, main, _| main.activate_window());
                window.remove_window();
            }));
        const LOGO_SIZE: f32 = 46.;
        let logo = h_flex()
            .absolute()
            .top_0()
            .justify_center()
            .size(px(LOGO_SIZE))
            .rounded_full()
            .bg(palette.background)
            .border_1()
            .border_color(palette.border)
            .cursor(CursorStyle::OpenHand)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            .child(
                svg()
                    .path(crate::assets::APP_MARK)
                    .size(px(30.))
                    .text_color(palette.foreground),
            );
        let card = v_flex()
            .relative()
            .w_full()
            .gap(px(6.))
            .px(px(16.))
            .pt(px(9.))
            .pb(px(16.))
            .rounded(px(16.))
            .bg(palette.background.opacity(0.9))
            .border_1()
            .border_color(palette.border)
            .text_color(palette.foreground)
            .text_size(px(14.))
            .line_height(px(20.))
            .child(header.child(expand))
            .child(content)
            .child(super::panel_view::render_grip(palette));
        // Measure the wrapped text, including the header, independently of the current window height.
        let stack = v_flex()
            .relative()
            .w_full()
            .flex_shrink_0()
            .items_center()
            .pt(px(LOGO_SIZE * 0.6))
            .child(card)
            .child(logo)
            .child(
                canvas(
                    |bounds, window, _| {
                        let height = bounds.size.height.ceil();
                        let current = window.viewport_size();
                        if height >= px(100.) && (height - current.height).abs() >= px(1.) {
                            window.resize(size(current.width, height));
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            );
        v_flex()
            .font_family(super::FONT)
            .size_full()
            .child(stack)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn preview_skips_thinking_and_blank_output() {
        let blocks = [
            Block::Text(" Step one ".into()),
            Block::Thinking("hidden".into(), None),
            Block::Text(" ".into()),
        ];
        assert_eq!(preview(&blocks).message, Some("Step one"));
    }

    #[test]
    fn only_a_finished_turn_gets_a_check() {
        assert_eq!(state(Status::Idle, false, Some(TurnStatus::Completed)).0, "Done");
        assert_eq!(state(Status::Running, false, Some(TurnStatus::Completed)).0, "Working");
        assert_eq!(state(Status::Idle, true, None).0, "Stopped");
        assert_eq!(state(Status::Idle, false, None).0, "Idle");
        assert_eq!(state(Status::NeedsYou, false, None).0, "Needs you");
    }
}
