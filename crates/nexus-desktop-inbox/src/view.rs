//! The Inbox's page: three tabs (All, Needs you, Unread), what needs the person first, then the rest. A row opens what
//! it is about; on hover it offers Mark read and Done. The app reads the notifications, adds its own rows and says what
//! a press does ([`InboxHost`]). Moved from Desktop's `workspace/inbox_view.rs`.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::buttons::{disclosure, glyph};
use nexus_desktop_ui::motion;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_values::ago::{Seconds, short_ago};

use crate::rules::{self, Entry, Filter, Mark, Moment};
use crate::state::InboxState;

/// The list's widest, as the Library's.
const MAX_WIDTH: f32 = 1080.;

/// What the page asks of its app.
pub trait InboxHost: Sized + 'static {
    fn inbox_state(&mut self) -> &mut InboxState;
    /// Shows another tab.
    fn show_inbox(&mut self, filter: Filter, cx: &mut Context<Self>);
    /// Reads the first page again after it failed.
    fn retry_inbox(&mut self, cx: &mut Context<Self>);
    /// Reads the next page.
    fn more_inbox(&mut self, cx: &mut Context<Self>);
    /// Marks everything read.
    fn read_inbox(&mut self, cx: &mut Context<Self>);
    /// Marks one row read, or puts it away. `remote`: it is Gateway's.
    fn mark_entry(&mut self, id: &str, remote: bool, mark: Mark, cx: &mut Context<Self>);
    /// Opens what a row is about.
    fn open_entry(&mut self, entry: &Entry, window: &mut Window, cx: &mut Context<Self>);
}

/// What the page draws.
pub struct InboxPage<'a> {
    pub state: &'a InboxState,
    /// The rows of the open tab, ordered (`rules::entries`).
    pub entries: Vec<Entry>,
    /// Something in any tab is unread, so "Read all" shows.
    pub any_unread: bool,
    /// What the page says where Gateway keeps no inbox for the person.
    pub unavailable: &'static str,
    /// The time now, in seconds since 1970.
    pub now: Seconds,
    /// The page is as narrow as a phone: its text gets the room of the margins.
    pub narrow: bool,
}

/// The Inbox's page.
pub fn inbox<H: InboxHost>(page: InboxPage<'_>, palette: Palette, cx: &mut Context<H>) -> impl IntoElement + use<H> {
    let InboxPage {
        state,
        entries,
        any_unread,
        unavailable,
        now,
        narrow,
    } = page;
    let filter = state.filter;
    let tabs = h_flex()
        .p(px(2.))
        .gap(px(2.))
        .rounded(px(8.))
        .bg(palette.hover)
        .children(Filter::ALL.map(|each| {
            h_flex()
                .id(SharedString::from(format!("inbox-tab-{}", each.label())))
                .role(gpui_kit::accesskit::Role::Button)
                .aria_label(each.label())
                .aria_selected(each == filter)
                .px(px(10.))
                .py(px(4.))
                .rounded(px(6.))
                .text_size(px(13.))
                .cursor_pointer()
                .when(each == filter, |chip| {
                    chip.bg(palette.selected).text_color(palette.strong)
                })
                .when(each != filter, |chip| {
                    chip.text_color(palette.muted)
                        .hover(|style| style.text_color(palette.strong))
                })
                .child(each.label())
                .on_click(cx.listener(move |this, _, _, cx| this.show_inbox(each, cx)))
        }));
    let body: AnyElement = if state.unavailable && entries.is_empty() {
        message("The Inbox isn't on here yet", unavailable, palette).into_any_element()
    } else if let (Some(error), true) = (&state.error, entries.is_empty()) {
        message(
            "Couldn't load the Inbox",
            &format!("{error} Try again in a moment."),
            palette,
        )
        .child(
            pill_button("inbox-retry", "Try again", palette)
                .mt(px(8.))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.retry_inbox(cx);
                })),
        )
        .into_any_element()
    } else if !state.loaded && entries.is_empty() {
        skeleton(palette).into_any_element()
    } else if entries.is_empty() {
        let (title, detail) = match filter {
            Filter::All => (
                "You're all caught up",
                "Questions, approvals and alerts for you show here.",
            ),
            Filter::Needs => (
                "Nothing needs you",
                "Approvals, questions and failures that wait on you show here.",
            ),
            Filter::Unread => ("No unread items", "Everything in your Inbox is read."),
        };
        message(title, detail, palette).into_any_element()
    } else {
        // Two sections, as Nexus UI's Inbox: what needs the person, then the rest. `entries` sorts needs first.
        let split = entries.partition_point(|entry| entry.needs_you);
        let needs = split;
        let mut first: Vec<AnyElement> = Vec::new();
        let mut rest: Vec<AnyElement> = Vec::new();
        let mut ix = 0;
        for mut group in rules::presentation_groups(entries) {
            let target = if group.items[0].needs_you {
                &mut first
            } else {
                &mut rest
            };
            if group.items.len() < 2 {
                target.push(inbox_row(state, ix, group.items.remove(0), now, palette, cx).into_any_element());
                ix += 1;
                continue;
            }
            let open = state.expanded.contains(&group.key);
            target.push(inbox_group(ix, open, &group, palette, cx).into_any_element());
            ix += 1;
            if open {
                for entry in group.items {
                    target.push(inbox_row(state, ix, entry, now, palette, cx).into_any_element());
                    ix += 1;
                }
            }
        }
        v_flex()
            .gap(px(16.))
            .when(!first.is_empty(), |list| {
                list.child(section("Needs you", Some(needs), palette).children(first))
            })
            .when(!rest.is_empty(), |list| {
                list.child(section("Ready and recent", None, palette).children(rest))
            })
            .when(state.next_cursor.is_some(), |list| {
                let loading = state.loading_more;
                list.child(
                    h_flex().justify_center().child(
                        pill_button("inbox-more", if loading { "Loading…" } else { "Load more" }, palette)
                            .when(loading, |button| button.cursor_default().text_color(palette.faint))
                            .on_click(cx.listener(|this, _, _, cx| this.more_inbox(cx))),
                    ),
                )
            })
            .into_any_element()
    };
    div().size_full().child(
        div()
            .id("inbox")
            .role(gpui_kit::accesskit::Role::Region)
            .aria_label("Inbox")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&state.scroll)
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(MAX_WIDTH))
                    // Centred in the main area, as every page there.
                    .mx_auto()
                    .px(px(if narrow { 16. } else { 48. }))
                    .pt(px(if narrow { 16. } else { 32. }))
                    .pb(px(48.))
                    .child(
                        v_flex()
                            .gap(px(4.))
                            .mb(px(24.))
                            .child(
                                div()
                                    .text_size(px(28.))
                                    .line_height(px(34.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.strong)
                                    .child("Inbox"),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(palette.faint)
                                    .child("What needs your attention in this organization."),
                            ),
                    )
                    .child(
                        h_flex()
                            .mb(px(16.))
                            .justify_between()
                            .child(tabs)
                            .when(any_unread, |row| {
                                row.child(
                                    pill_button("inbox-read-all", "Read all", palette)
                                        .on_click(cx.listener(|this, _, _, cx| this.read_inbox(cx))),
                                )
                            }),
                    )
                    .when_some(state.note.clone(), |column, note| {
                        column.child(
                            div()
                                .mb(px(8.))
                                .text_size(px(13.))
                                .text_color(palette.destructive)
                                .child(note),
                        )
                    })
                    .child(body),
            ),
    )
}

/// A daily account group or same-kind activity row; a click reveals every original event and its actions.
fn inbox_group<H: InboxHost>(
    ix: usize,
    open: bool,
    group: &rules::PresentationGroup,
    palette: Palette,
    cx: &mut Context<H>,
) -> impl IntoElement + use<H> {
    let count: u64 = group.items.iter().map(|entry| entry.count.max(1)).sum();
    let head = &group.items[0];
    let title = if head.moment == Moment::Security && !head.needs_you {
        group.title.clone()
    } else {
        match head.title.strip_suffix(" a call") {
            Some(stem) => format!("{stem} {count} calls"),
            None => format!("{} ×{count}", head.title),
        }
    };
    let unread = group.items.iter().any(|entry| !entry.read);
    let icon_color = match head.moment {
        Moment::Error => palette.destructive,
        _ if head.needs_you => palette.strong,
        _ => palette.icon,
    };
    let key = group.key.clone();
    h_flex()
        .id(("inbox-group", ix))
        .role(gpui_kit::accesskit::Role::Button)
        .aria_label(title.clone())
        .aria_expanded(open)
        .tab_index(0)
        .w_full()
        .min_h(px(56.))
        .pr(px(12.))
        .rounded(px(8.))
        .text_size(px(13.))
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .focus_visible(|style| style.bg(palette.hover))
        .active(|style| style.bg(palette.selected))
        .child(
            h_flex().w(px(22.)).flex_none().justify_center().child(
                div()
                    .size(px(6.))
                    .rounded_full()
                    .when(unread, |dot| dot.bg(palette.strong)),
            ),
        )
        .child(
            div()
                .w(px(16.))
                .mr(px(12.))
                .flex_none()
                .child(glyph(moment_icon(head.moment), icon_color)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(
                    div()
                        .truncate()
                        .text_color(if unread { palette.strong } else { palette.muted })
                        .when(unread, |title| title.font_weight(FontWeight::MEDIUM))
                        .child(title),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(palette.faint)
                        .child(head.context.clone()),
                ),
        )
        .child(disclosure("disclosure", open, palette.faint))
        .on_click(cx.listener(move |this, _, _, cx| {
            let expanded = &mut this.inbox_state().expanded;
            if !expanded.remove(&key) {
                expanded.insert(key.clone());
            }
            cx.notify();
        }))
}

fn inbox_row<H: InboxHost>(
    state: &InboxState,
    ix: usize,
    entry: Entry,
    now: Seconds,
    palette: Palette,
    cx: &mut Context<H>,
) -> impl IntoElement + use<H> {
    let icon_color = match entry.moment {
        Moment::Error => palette.destructive,
        _ if entry.needs_you => palette.strong,
        _ => palette.icon,
    };
    // On hover the row's actions open left of its time: their width eases in, the title truncates into the room
    // they take, and the time stays where it is. A Gateway item offers Mark read and Done; a Code session leaves
    // the Inbox when it runs again, so it shows what a click on the row does (Approve, Open).
    let is_gateway = entry.remote;
    let (can_read, can_done) = entry.hover_actions();
    let hovered = state.hovered.as_deref() == Some(entry.id.as_str());
    let buttons = h_flex()
        .gap(px(4.))
        .when(can_read, |row| {
            let id = entry.id.clone();
            row.child(
                pill_button(("inbox-read", ix), "Mark read", palette).on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.mark_entry(&id, is_gateway, Mark::Read, cx);
                })),
            )
        })
        .when(can_done, |row| {
            let id = entry.id.clone();
            row.child(
                pill_button(("inbox-done", ix), "Done", palette).on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.mark_entry(&id, is_gateway, Mark::Done, cx);
                })),
            )
        });
    let opens = entry.target.is_some();
    // Completed sessions open from the row without an extra action pill.
    let pill = (!is_gateway && opens && entry.moment != Moment::Finished).then(|| {
        h_flex()
            .h(px(24.))
            .px(px(10.))
            .rounded_full()
            .bg(palette.selected)
            .text_size(px(12.))
            .text_color(palette.strong)
            .child(entry.action)
    });
    let has_actions = pill.is_some() || can_read || can_done;
    // 12 px from the text; the time keeps its own 12 px.
    let actions = has_actions.then(|| {
        h_flex()
            .pl(px(12.))
            .gap(px(4.))
            .children(pill)
            .child(buttons)
            .into_any_element()
    });
    let open = entry.clone();
    let hover_id = entry.id.clone();
    h_flex()
        .id(("inbox-row", ix))
        .role(gpui_kit::accesskit::Role::Button)
        .aria_label(entry.title.clone())
        .tab_index(0)
        .when(has_actions, |row| {
            row.on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                let state = &mut this.inbox_state();
                if *hovered {
                    state.hovered = Some(hover_id.clone());
                } else if state.hovered.as_deref() == Some(hover_id.as_str()) {
                    state.hovered = None;
                } else {
                    return;
                }
                cx.notify();
            }))
        })
        .w_full()
        .min_h(px(56.))
        .pr(px(12.))
        .rounded(px(8.))
        .text_size(px(13.))
        .when(opens, |row| row.cursor_pointer())
        .hover(|style| style.bg(palette.hover))
        .focus_visible(|style| style.bg(palette.hover))
        .active(|style| style.bg(palette.selected))
        // The unread dot sits in the gutter, so read and unread titles start at the same x.
        .child(
            h_flex().w(px(22.)).flex_none().justify_center().child(
                div()
                    .size(px(6.))
                    .rounded_full()
                    .when(!entry.read, |dot| dot.bg(palette.strong)),
            ),
        )
        .child(
            div()
                .w(px(16.))
                .mr(px(12.))
                .flex_none()
                .child(glyph(moment_icon(entry.moment), icon_color)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(
                    h_flex()
                        .min_w(px(0.))
                        .gap(px(4.))
                        .child(
                            div()
                                .truncate()
                                .text_color(if entry.read { palette.muted } else { palette.strong })
                                .when(!entry.read, |title| title.font_weight(FontWeight::MEDIUM))
                                .child(entry.title.clone()),
                        )
                        .when(entry.count > 1, |title| {
                            title.child(
                                div()
                                    .flex_none()
                                    .text_color(palette.faint)
                                    .child(format!("×{}", entry.count)),
                            )
                        }),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(palette.faint)
                        .child(entry.context.clone()),
                ),
        )
        .when_some(actions, |row, actions| {
            row.child(motion::reveal_width(
                SharedString::from(format!("inbox-actions-{}", entry.id)),
                hovered,
                Some(actions),
            ))
        })
        // The time never hides: rows keep one right edge while the actions come and go.
        .child(
            div()
                .flex_none()
                .ml(px(12.))
                .text_size(px(12.))
                .text_color(palette.faint)
                .child(ago(&entry, now)),
        )
        .on_click(cx.listener(move |this, _, window, cx| this.open_entry(&open, window, cx)))
}

fn moment_icon(moment: Moment) -> Lucide {
    match moment {
        Moment::Approval => Lucide::Hand,
        Moment::Error => Lucide::TriangleAlert,
        Moment::Request => Lucide::Users,
        Moment::Billing => Lucide::CreditCard,
        Moment::Security => Lucide::ShieldCheck,
        Moment::Integration => Lucide::Plug,
        Moment::Activity => Lucide::Bell,
        Moment::Finished => Lucide::Check,
    }
}

/// "now", "5m", "2h", "3d", then the day, as the Library's Updated column.
fn ago(entry: &Entry, now: Seconds) -> String {
    if !entry.at.is_empty() {
        return short_ago(&entry.at, now);
    }
    let Some(ms) = entry.at_ms else {
        return String::new();
    };
    match (now - ms / 1000).max(0) {
        s if s < 60 => "now".into(),
        s if s < 3600 => format!("{}m", s / 60),
        s if s < 86_400 => format!("{}h", s / 3600),
        s => format!("{}d", s / 86_400),
    }
}

/// A section of the list: its title, with a count for "Needs you", over its rows.
fn section(title: &'static str, count: Option<usize>, palette: Palette) -> Div {
    v_flex().child(
        h_flex()
            .h(px(32.))
            // Lined up with the tabs and the title above.
            .pl(px(0.))
            .gap(px(8.))
            .text_size(px(12.))
            .text_color(palette.faint)
            .child(title)
            .when_some(count, |head, count| {
                head.child(
                    div()
                        .px(px(6.))
                        // 1 px above and below: the digit's glyphs keep 2 px from the pill's edge.
                        .py(px(1.))
                        .rounded_full()
                        .bg(palette.hover)
                        .text_size(px(11.))
                        .text_color(palette.muted)
                        .child(count.to_string()),
                )
            }),
    )
}

/// A small filled button: no outline, the fill steps up on hover.
fn pill_button(id: impl Into<ElementId>, text: &'static str, palette: Palette) -> Stateful<Div> {
    h_flex()
        .id(id)
        .role(gpui_kit::accesskit::Role::Button)
        .aria_label(text)
        .flex_none()
        .h(px(24.))
        .px(px(10.))
        .rounded_full()
        .bg(palette.selected)
        .text_size(px(12.))
        .text_color(palette.foreground)
        .cursor_pointer()
        .hover(|style| style.bg(palette.border).text_color(palette.strong))
        .active(|style| style.opacity(0.85))
        .child(text)
}

fn message(title: &str, detail: &str, palette: Palette) -> Div {
    v_flex()
        .items_center()
        .py(px(64.))
        .gap(px(8.))
        .child(
            div()
                .text_size(px(15.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.strong)
                .child(title.to_string()),
        )
        .child(
            div()
                .max_w(px(420.))
                .text_center()
                .text_size(px(13.))
                .text_color(palette.faint)
                .child(detail.to_string()),
        )
}

/// Five grey rows the size of the list while the first read runs.
fn skeleton(palette: Palette) -> Div {
    v_flex().children((0..5).map(|ix| {
        h_flex()
            .min_h(px(56.))
            .gap(px(12.))
            .pl(px(24.))
            .pr(px(12.))
            .child(div().size(px(16.)).rounded(px(4.)).bg(palette.hover))
            .child(
                v_flex()
                    .gap(px(6.))
                    .child(
                        div()
                            .h(px(10.))
                            .w(px(200. + (ix % 3) as f32 * 60.))
                            .rounded(px(4.))
                            .bg(palette.hover),
                    )
                    .child(div().h(px(8.)).w(px(140.)).rounded(px(4.)).bg(palette.hover)),
            )
    }))
}
