//! Search, direct-message setup and profiles occupy the same place beside
//! the conversation. Compact windows use it as one screen with a back action.
use super::{Channels, Mode, Scope};
use crate::{
    palette::Palette,
    tokens,
    view::{action, button, parts::label},
};
use gpui_kit::{
    component::{
        h_flex,
        input::{Input, MoveDown, MoveUp},
        v_flex,
    },
    prelude::*,
    *,
};

/// Center a late match in the visible line. Regex positions are byte offsets in
/// the original text, including when a Unicode case fold changes its length.
fn excerpt(text: &str, matcher: Option<&regex::Regex>) -> (String, Option<std::ops::Range<usize>>) {
    let hit = matcher.and_then(|re| re.find(text));
    let start = hit.map_or(0, |m| {
        let prefix = &text[..m.start()];
        let mut chars = prefix.char_indices().rev();
        let Some((near, _)) = chars.nth(15) else { return 0 };
        let Some((far, _)) = chars.nth(7) else { return 0 };
        prefix[far..near].rfind(char::is_whitespace).map_or(near, |i| {
            let rest = &prefix[far + i..];
            far + i + rest.len() - rest.trim_start().len()
        })
    });
    let mut line = if start == 0 { String::new() } else { "…".to_owned() };
    let range = hit.map(|m| (line.len() + m.start() - start)..(line.len() + m.end() - start));
    let end = hit.map_or(start, |m| m.end());
    let limit = text[end..]
        .char_indices()
        .nth(120)
        .map_or(text.len(), |(index, _)| end + index);
    line.push_str(&text[start..limit].replace(['\n', '\r'], " "));
    if limit < text.len() {
        line.push('…');
    }
    (line, range)
}

impl Channels {
    pub(crate) fn conversation_panel(&self, width: f32, compact: bool, p: Palette, cx: &Context<Self>) -> Div {
        let panel = &self.conversations;
        let frame = v_flex()
            .min_w_0()
            .min_h_0()
            .h_full()
            .when(width > 0., |d| {
                d.flex_none()
                    .w(px(width))
                    .border_l_1()
                    .border_color(p.control_ring(false))
            })
            .when(width == 0., |d| d.flex_1())
            .debug_selector(|| "board-side-panel".into());
        match panel.mode {
            Some(Mode::Profile) => return frame.child(self.profile(p)),
            Some(Mode::People) => return frame.child(self.people_list(compact, p, cx)),
            _ => {}
        }
        let mut body = frame.pt(px(16.)).gap(px(12.)).child(
            h_flex()
                .px(px(16.))
                .gap(px(8.))
                .flex_none()
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.move_match(false, cx)))
                        .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.move_match(true, cx)))
                        .child(Input::new(&panel.input)),
                )
                .child(
                    button(
                        "submit-panel",
                        if panel.running.is_some() {
                            "Searching…"
                        } else {
                            "Search"
                        },
                    )
                    .debug_selector(|| "board-submit-panel".into())
                    .bg(p.primary)
                    .text_color(p.primary_foreground)
                    .on_click(cx.listener(|this, _, w, cx| this.submit_panel(w, cx))),
                ),
        );
        if let Some(problem) = &panel.error {
            body = body.child(div().px(px(20.)).text_color(p.destructive).child(problem.clone()));
        }
        if panel.results.is_none() {
            return body.when(panel.error.is_none() && panel.running.is_none(), |d| {
                d.child(
                    div()
                        .px(px(20.))
                        .text_color(p.secondary)
                        .child("Search channels and direct messages you can read."),
                )
            });
        }
        let mut tabs = h_flex()
            .px(px(12.))
            .flex_none()
            .gap(px(4.))
            .border_b_1()
            .border_color(p.control_ring(false));
        for (scope, name) in [
            (Scope::Workspace, "All messages".to_string()),
            (
                Scope::Here,
                panel
                    .origin
                    .as_ref()
                    .map(|path| format!("In {}", self.conversation_name(path)))
                    .unwrap_or_default(),
            ),
            (Scope::Direct, "DMs".to_string()),
        ] {
            if name.is_empty() || (scope == Scope::Direct && self.directory.rooms.is_none()) {
                continue;
            }
            tabs = tabs.child(
                action(format!("scope-{scope:?}"), name, p)
                    .min_w_0()
                    .truncate()
                    .h(px(tokens::ROW_HEIGHT))
                    .rounded_none()
                    .when(scope == panel.scope, |c| {
                        c.text_color(p.strong).border_b_2().border_color(p.strong)
                    })
                    .on_click(cx.listener(move |this, _, w, cx| this.change_scope(scope, w, cx))),
            );
        }
        body.child(tabs).child(self.search_results(p, cx)).child(
            label("↑ ↓  Choose       Enter  Open       Esc  Close", p)
                .flex_none()
                .mx(px(20.))
                .my(px(12.)),
        )
    }

    fn search_results(&self, p: Palette, cx: &Context<Self>) -> Div {
        let panel = &self.conversations;
        let count = self.matches().count();
        let mut body = v_flex().flex_1().min_h_0().min_w_0();
        let slack = panel
            .results
            .as_ref()
            .and_then(|results| results.slack.as_ref())
            .filter(|_| panel.scope == Scope::Workspace);
        if count == 0 {
            body = body.child(label("No matching messages in this view.", p).mx(px(20.)).my(px(8.)));
        } else {
            let view = cx.weak_entity();
            let list = uniform_list("board-matches", count, move |range, _, cx| {
                view.update(cx, |this, cx| {
                    range
                        .filter_map(|i| {
                            let message = this.matches().nth(i)?;
                            let place = this.conversation_name(&message.channel);
                            let context = match (message.re.is_some(), this.directory.room(&message.channel).is_some())
                            {
                                (true, true) => format!("Reply in DM with {place}"),
                                (false, true) => format!("DM with {place}"),
                                (true, false) => format!("Reply in {place}"),
                                _ => place,
                            };
                            let name = this.author_label(message).to_owned();
                            let (text, range) =
                                excerpt(&this.readable(&message.text), this.conversations.matcher.as_ref());
                            let marked = StyledText::new(text.clone()).with_highlights(range.map(|r| {
                                (
                                    r,
                                    HighlightStyle {
                                        font_weight: Some(FontWeight::BOLD),
                                        color: Some(p.strong),
                                        ..Default::default()
                                    },
                                )
                            }));
                            Some(
                                v_flex()
                                    .w_full()
                                    .min_w_0()
                                    .h(px(96.))
                                    .px(px(12.))
                                    .py(px(4.))
                                    .child(
                                        crate::ui::buttons::focusable(v_flex().id(("board-hit", i)), p)
                                            .debug_selector(|| "board-match".into())
                                            .aria_label(format!("{name} in {context}, {text}"))
                                            .size_full()
                                            .rounded(px(tokens::ROW_RADIUS))
                                            .p(px(12.))
                                            .gap(px(4.))
                                            .cursor_pointer()
                                            .when(i == this.conversations.highlighted, |d| d.bg(p.selected))
                                            .hover(move |s| s.bg(p.hover))
                                            .child(
                                                h_flex()
                                                    .gap(px(8.))
                                                    .child(crate::view::title(name, p).min_w_0().text_size(px(13.)))
                                                    .child(label(crate::view::short_date(&message.created_at), p)),
                                            )
                                            .child(div().w_full().truncate().text_color(p.foreground).child(marked))
                                            .child(label(context, p))
                                            .on_click(cx.listener(move |this, _, w, cx| this.open_match(i, w, cx))),
                                    )
                                    .into_any_element(),
                            )
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
            })
            .track_scroll(&panel.scroll);
            body = body.child(div().flex_1().min_h_0().child(list.size_full()));
        }
        if let Some(slack) = slack {
            let mut earlier = v_flex()
                .id("slack-matches")
                .overflow_y_scroll()
                .max_h(relative(0.35))
                .flex_none()
                .border_t_1()
                .border_color(p.control_ring(false))
                .p(px(16.))
                .gap(px(8.))
                .child(label("Earlier in Slack", p));
            if slack.error.is_some() {
                earlier = earlier.child("Slack search is unavailable. Try again later.");
            } else if slack.matches.is_empty() {
                earlier = earlier.child("No matches in Slack.");
            }
            for (i, hit) in slack.matches.iter().enumerate() {
                let Some(url) = hit.archive_url() else { continue };
                let channel = hit.channel_name.as_deref().unwrap_or(&hit.channel_id);
                earlier = earlier.child(
                    action(format!("slack-hit-{i}"), format!("#{channel} · {} ↗", hit.text), p)
                        .truncate()
                        .flex_none()
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                );
            }
            body = body.child(earlier);
        }
        body
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_late_match_survives_clipping_unicode_and_literal_punctuation() {
        let matcher = regex::Regex::new(r"(?i)ação\?").unwrap();
        let (line, range) = super::excerpt("Antes da revisão das imagens\nAÇÃO? Fica bem.", Some(&matcher));
        assert!(line.starts_with('…'));
        assert!(!line.contains('\n'));
        assert_eq!(&line[range.unwrap()], "AÇÃO?");
        let (line, _) = super::excerpt("Can you try it at AÇÃO?", Some(&matcher));
        assert!(line.starts_with("Can you"));
        let (line, range) = super::excerpt("No match", Some(&matcher));
        assert_eq!(line, "No match");
        assert!(range.is_none());
    }
}
