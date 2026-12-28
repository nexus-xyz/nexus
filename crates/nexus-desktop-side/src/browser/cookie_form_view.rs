//! How the "Import sign-ins" form draws each phase.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::Input;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::cookies::{self, Mark, Outcome, Read, Sources};
use super::{CookieForm, FormEvent, Phase, button, list_box, mark, menu_box, menu_row, meta, note, outcome_mark};
use super::{UNAVAILABLE, group, primary_button, row, small_icon_button};
use crate::palette::Palette;
use crate::ui::menu::MenuTrigger as _;

/// The most the site list grows before it scrolls: seven rows and the All row.
const LIST_MAX: f32 = 8. * crate::tokens::ROW_HEIGHT + 56.;

impl CookieForm {
    fn render_head(&self, title: SharedString, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .min_h(px(28.))
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::MEDIUM)
                    .child(title),
            )
            .child(
                small_icon_button("cookie-import-close", Lucide::X, palette)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(FormEvent::Close))),
            )
    }

    /// The profile's pill and its menu: each profile with how many sites it holds.
    fn render_profile(&self, found: &Sources, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.menu;
        let (browser, profile) = found
            .profiles
            .get(self.chosen)
            .map(|profile| profile.names())
            .unwrap_or_default();
        let trigger = h_flex()
            .id("cookie-profile")
            .flex_none()
            .h(px(28.))
            .pl(px(12.))
            .pr(px(8.))
            .gap(px(6.))
            .rounded(px(crate::tokens::radius::PILL))
            .border_1()
            .border_color(palette.border)
            .bg(crate::field_fill(palette))
            .text_size(px(12.))
            .cursor_pointer()
            .hover(|style| style.bg(palette.hover))
            .child(browser.to_string())
            .when(!profile.is_empty(), |pill| {
                pill.child(div().text_color(palette.muted).child(format!("· {profile}")))
            })
            .child(Icon::new(Lucide::ChevronDown).size(px(12.)).text_color(palette.muted))
            .menu_trigger(
                open,
                cx,
                |this: &Self| this.menu,
                |this, _, cx| {
                    this.menu = !this.menu;
                    cx.notify();
                },
            );
        let menu = open.then(|| {
            let rows = found.profiles.iter().enumerate().map(|(index, profile)| {
                let (browser, name) = profile.names();
                let count = match &profile.sites {
                    Ok(sites) if sites.len() == 1 => "1 site".to_string(),
                    Ok(sites) => format!("{} sites", sites.len()),
                    Err(_) => "could not be read".into(),
                };
                let hint = if name.is_empty() {
                    count
                } else {
                    format!("{name} · {count}")
                };
                menu_row(
                    ("cookie-profile-pick", index),
                    browser.to_string().into(),
                    Some(hint.into()),
                    index == self.chosen,
                    palette,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.choose(index, cx)))
            });
            div().absolute().left_0().top(px(30.)).child(
                deferred(
                    anchored()
                        .anchor(Anchor::TopLeft)
                        .snap_to_window_with_margin(px(8.))
                        .child(
                            menu_box("cookie-profile-menu", 260., palette)
                                .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                                    this.menu = false;
                                    cx.notify();
                                }))
                                .children(rows),
                        ),
                )
                .with_priority(1),
            )
        });
        div().relative().child(trigger).children(menu)
    }

    fn render_search(&self, palette: Palette) -> impl IntoElement {
        h_flex()
            .flex_1()
            .min_w_0()
            .h(px(28.))
            .px(px(10.))
            .gap(px(8.))
            .rounded(px(crate::tokens::radius::CONTROL))
            .bg(crate::field_fill(palette))
            .child(Icon::new(Lucide::Search).size(px(13.)).text_color(palette.muted))
            .child(
                div()
                    .flex_1()
                    .text_size(px(12.))
                    .child(Input::new(&self.search).appearance(false)),
            )
    }

    fn render_picking(&self, found: &Sources, palette: Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let sites = self.sites();
        let page = cookies::page_site(sites, &self.page);
        let query = self.search.read(cx).value().to_string();
        let shown = cookies::shown(sites, page, &query);
        let picked = self.picked.len();
        let mut list = list_box(palette).child(
            row("cookie-all", palette)
                .mb(px(2.))
                .border_b_1()
                .border_color(palette.border)
                .cursor_pointer()
                .hover(|style| style.bg(palette.hover))
                .child(mark(cookies::all_mark(picked, sites.len()), palette))
                .child(div().flex_1().child("All sites"))
                .child(meta(format!("{picked} of {}", sites.len()), palette))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_all(cx))),
        );
        let mut scroller = v_flex().id("cookie-sites").max_h(px(LIST_MAX)).overflow_y_scroll();
        // Labels only when the page's site leads the list.
        let page_first = page.is_some() && shown.first() == page.as_ref();
        for (place, index) in shown.iter().copied().enumerate() {
            match place {
                0 if page_first => scroller = scroller.child(group("This page", palette)),
                1 if page_first => scroller = scroller.child(group("Other sites", palette)),
                _ => {}
            }
            let site = &sites[index];
            let name = site.name.clone();
            let hint = cookies::host_hint(site);
            let state = if self.picked.contains(&site.name) {
                Mark::On
            } else {
                Mark::Off
            };
            scroller = scroller.child(
                row(("cookie-site", index), palette)
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.hover))
                    .child(mark(state, palette))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(6.))
                            .child(div().flex_none().child(site.name.clone()))
                            .when(!hint.is_empty(), |line| {
                                line.child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(12.))
                                        .text_color(palette.faint)
                                        .child(hint),
                                )
                            }),
                    )
                    .child(meta(cookies::outcome_label(&Outcome::Copied(site.cookies)), palette))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle(name.clone(), cx))),
            );
        }
        if shown.is_empty() {
            scroller = scroller.child(row("cookie-none", palette).child(note("No site matches.", palette)));
        }
        list = list.child(scroller);
        let foot_note = if picked > 1 && picked >= sites.len() {
            cookies::all_note(picked)
        } else {
            cookies::STAYS.to_string()
        };
        let go = primary_button("cookie-import-go", cookies::import_label(picked), palette);
        let go = if picked == 0 {
            go.opacity(UNAVAILABLE).cursor_default()
        } else {
            go.on_click(cx.listener(|this, _, _, cx| {
                let sites = this.picked_in_order();
                this.import(sites, cx);
            }))
        };
        let profile_sites = found.profiles.get(self.chosen).map(|profile| profile.sites.as_ref());
        vec![
            h_flex()
                .gap(px(8.))
                .child(
                    div()
                        .w(px(40.))
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(palette.muted)
                        .child("From"),
                )
                .child(self.render_profile(found, palette, cx))
                .child(self.render_search(palette))
                .into_any_element(),
            match profile_sites {
                Some(Err(problem)) => note(problem.clone(), palette).into_any_element(),
                _ => list.into_any_element(),
            },
            h_flex()
                .gap(px(8.))
                .child(note(foot_note, palette))
                .child(go)
                .into_any_element(),
        ]
    }

    /// The picked sites while they import or after: each with its mark and words.
    fn render_outcomes(&self, read: &Read, outcomes: &[Outcome], palette: Palette) -> impl IntoElement {
        list_box(palette).children(read.sites.iter().enumerate().map(|(index, site)| {
            let outcome = outcomes.get(index).unwrap_or(&Outcome::Waiting);
            row(("cookie-done", index), palette)
                .child(outcome_mark(index, outcome, palette))
                .child(div().flex_1().min_w_0().truncate().child(site.clone()))
                .child(meta(cookies::outcome_label(outcome), palette))
        }))
    }
}

impl Render for CookieForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.global::<crate::pages::Theme>().0;
        let found = self.sources.clone().unwrap_or_default();
        let mut body: Vec<AnyElement> = Vec::new();
        let title: SharedString = match &self.phase {
            Phase::Looking => {
                body.push(
                    list_box(palette)
                        .child(
                            row("cookie-looking", palette)
                                .child(crate::ui::buttons::icon_slot(crate::motion::loader(
                                    "cookie-look",
                                    px(14.),
                                    palette.muted,
                                )))
                                .child(note("Looking for your browsers…", palette)),
                        )
                        .into_any_element(),
                );
                "Import sign-ins".into()
            }
            Phase::Picking if found.profiles.is_empty() => {
                body.extend(cookies::source_notice(&found).map(|notice| note(notice, palette).into_any_element()));
                body.extend(
                    found
                        .warnings
                        .iter()
                        .map(|warning| note(warning.clone(), palette).into_any_element()),
                );
                if found.supported {
                    body.push(
                        h_flex()
                            .justify_end()
                            .child(
                                button("cookie-look-again", "Look again", palette)
                                    .on_click(cx.listener(|this, _, _, cx| this.look(cx))),
                            )
                            .into_any_element(),
                    );
                }
                "Import sign-ins".into()
            }
            Phase::Picking => {
                body.extend(self.render_picking(&found, palette, cx));
                "Import sign-ins".into()
            }
            Phase::Reading(sites) => {
                let read = Read {
                    cookies: Vec::new(),
                    sites: sites.clone(),
                    undecrypted: Default::default(),
                    warning: None,
                };
                body.push(self.render_outcomes(&read, &[], palette).into_any_element());
                let browser = found
                    .profiles
                    .get(self.chosen)
                    .map_or("the browser", |profile| profile.names().0);
                body.push(
                    h_flex()
                        .gap(px(8.))
                        .child(note(
                            format!("Your keyring may ask to let Nexus read {browser}'s key."),
                            palette,
                        ))
                        .child(primary_button("cookie-importing", "Importing…", palette).opacity(UNAVAILABLE))
                        .into_any_element(),
                );
                "Importing sign-ins".into()
            }
            Phase::Writing(read, outcomes) => {
                body.push(self.render_outcomes(read, outcomes, palette).into_any_element());
                body.push(
                    h_flex()
                        .justify_end()
                        .child(primary_button("cookie-importing", "Importing…", palette).opacity(UNAVAILABLE))
                        .into_any_element(),
                );
                "Importing sign-ins".into()
            }
            Phase::Done(read, outcomes) => {
                body.push(self.render_outcomes(read, outcomes, palette).into_any_element());
                body.extend(cookies::failure_note(read, outcomes).map(|why| note(why, palette).into_any_element()));
                let failed: Vec<String> = read
                    .sites
                    .iter()
                    .zip(outcomes)
                    .filter(|(_, outcome)| **outcome == Outcome::Failed)
                    .map(|(site, _)| site.clone())
                    .collect();
                let copied = outcomes.iter().any(|outcome| matches!(outcome, Outcome::Copied(_)));
                body.push(
                    h_flex()
                        .gap(px(8.))
                        .child(note(
                            if copied {
                                "The page reloaded with the new sign-ins."
                            } else {
                                ""
                            },
                            palette,
                        ))
                        .when(!failed.is_empty(), |foot| {
                            foot.child(
                                button("cookie-retry", "Try again", palette)
                                    .on_click(cx.listener(move |this, _, _, cx| this.import(failed.clone(), cx))),
                            )
                        })
                        .child(
                            primary_button("cookie-done", "Done", palette)
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(FormEvent::Close))),
                        )
                        .into_any_element(),
                );
                cookies::headline(outcomes).into()
            }
        };
        v_flex()
            .id("cookie-import")
            .flex_none()
            .gap(px(10.))
            .px(px(12.))
            .pt(px(4.))
            .pb(px(12.))
            .border_b_1()
            .border_color(palette.border)
            .text_color(palette.foreground)
            .child(self.render_head(title, palette, cx))
            .children(body)
            .children(self.said.clone().map(|said| note(said, palette)))
    }
}
