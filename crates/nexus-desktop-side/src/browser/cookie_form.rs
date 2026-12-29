//! The "Import sign-ins" form under the address bar, not in a dialog, so the page stays in view (design
//! `pag_lYpVnG4RrTvt`, P1). It picks a browser profile, lists the sites that profile holds cookies for with the
//! page's site first and picked, and imports the picked ones. What it shows and decides is in `cookies.rs`.

use std::collections::HashSet;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_browser::cookies::listing::Site;

use super::cookies::{self, Mark, Outcome, Read, Sources};
use crate::palette::Palette;
use crate::ui::buttons::{button, primary_button, small_icon_button};
use crate::ui::menu::{UNAVAILABLE, menu_box, menu_row};

/// What the form asks of its browser.
pub enum FormEvent {
    /// Write these cookies, and report with [`CookieForm::progress`] and [`CookieForm::done`].
    Write(Read),
    Close,
}

enum Phase {
    Looking,
    Picking,
    /// Reading the picked sites' cookies; the keyring may ask.
    Reading(Vec<String>),
    Writing(Read, Vec<Outcome>),
    Done(Read, Vec<Outcome>),
}

pub struct CookieForm {
    page: String,
    search: Entity<InputState>,
    sources: Option<Sources>,
    chosen: usize,
    picked: HashSet<String>,
    menu: bool,
    phase: Phase,
    said: Option<String>,
    _search: Subscription,
    _task: Option<Task<()>>,
}

impl EventEmitter<FormEvent> for CookieForm {}

impl CookieForm {
    /// The form for the page of site `page` (`cookies::site_of`), which it picks when a profile has it.
    pub fn new(page: String, window: &mut Window, cx: &mut Context<Self>) -> CookieForm {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Find a site"));
        let watch = cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if let InputEvent::Change = event {
                cx.notify();
            }
        });
        let mut form = CookieForm {
            page,
            search,
            sources: None,
            chosen: 0,
            picked: HashSet::new(),
            menu: false,
            phase: Phase::Looking,
            said: None,
            _search: watch,
            _task: None,
        };
        form.look(cx);
        form
    }

    /// Look for the browser profiles and their sites again.
    fn look(&mut self, cx: &mut Context<Self>) {
        self.phase = Phase::Looking;
        self.said = None;
        self._task = Some(cx.spawn(async move |this, cx| {
            let found = cx.background_spawn(async move { cookies::discover() }).await;
            let _ = this.update(cx, |this, cx| {
                this.sources = Some(found);
                this.choose(0, cx);
            });
        }));
        cx.notify();
    }

    fn sites(&self) -> &[Site] {
        self.sources
            .as_ref()
            .and_then(|found| found.profiles.get(self.chosen))
            .and_then(|profile| profile.sites.as_deref().ok())
            .unwrap_or_default()
    }

    /// Show profile `index`, with only the page's site picked.
    fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        self.chosen = index;
        self.menu = false;
        self.phase = Phase::Picking;
        self.picked = cookies::page_site(self.sites(), &self.page)
            .map(|site| self.sites()[site].name.clone())
            .into_iter()
            .collect();
        cx.notify();
    }

    fn toggle(&mut self, name: String, cx: &mut Context<Self>) {
        if !self.picked.remove(&name) {
            self.picked.insert(name);
        }
        cx.notify();
    }

    fn toggle_all(&mut self, cx: &mut Context<Self>) {
        let names: Vec<String> = self.sites().iter().map(|site| site.name.clone()).collect();
        if self.picked.len() >= names.len() {
            self.picked.clear();
        } else {
            self.picked = names.into_iter().collect();
        }
        cx.notify();
    }

    /// Read `sites` in the chosen profile, then hand the cookies to the browser to write.
    fn import(&mut self, sites: Vec<String>, cx: &mut Context<Self>) {
        let Some(profile) = self.sources.as_ref().and_then(|found| found.profiles.get(self.chosen)) else {
            return;
        };
        let source = profile.id.clone();
        self.phase = Phase::Reading(sites.clone());
        self.said = None;
        cx.notify();
        self._task = Some(cx.spawn(async move |this, cx| {
            let read = cx.background_spawn(async move { cookies::read(&source, sites) }).await;
            let _ = this.update(cx, |this, cx| match read {
                Ok(read) => {
                    let waiting = vec![Outcome::Waiting; read.sites.len()];
                    this.phase = Phase::Writing(read.clone(), waiting);
                    cx.emit(FormEvent::Write(read));
                    cx.notify();
                }
                Err(problem) => this.finish(problem, cx),
            });
        }));
    }

    /// The picked sites, in the list's order.
    fn picked_in_order(&self) -> Vec<String> {
        self.sites()
            .iter()
            .filter(|site| self.picked.contains(&site.name))
            .map(|site| site.name.clone())
            .collect()
    }

    /// The import stopped before writing: back to the list, saying why.
    pub fn finish(&mut self, said: String, cx: &mut Context<Self>) {
        self.phase = Phase::Picking;
        self.said = Some(said);
        cx.notify();
    }

    /// Some sites' writes ended while others still wait.
    pub fn progress(&mut self, outcomes: Vec<Outcome>, cx: &mut Context<Self>) {
        if let Phase::Writing(_, shown) = &mut self.phase {
            *shown = outcomes;
            cx.notify();
        }
    }

    /// Every write ended, or the wait ran out. Only a form that is writing changes.
    pub fn done(&mut self, outcomes: Vec<Outcome>, cx: &mut Context<Self>) {
        if let Phase::Writing(read, _) = &mut self.phase {
            self.phase = Phase::Done(std::mem::take(read), outcomes);
            cx.notify();
        }
    }
}

/// A row's round check, as the sidebar's select mode draws it.
fn mark(state: Mark, palette: Palette) -> impl IntoElement {
    let ring = div()
        .size(px(14.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center();
    let ring = match state {
        Mark::On => ring.bg(palette.primary).child(
            Icon::new(Lucide::Check)
                .size(px(10.))
                .text_color(palette.primary_foreground),
        ),
        Mark::Part => ring
            .border_1()
            .border_color(palette.primary)
            .child(div().w(px(7.)).h(px(1.5)).rounded(px(1.)).bg(palette.primary)),
        Mark::Off => ring.border_1().border_color(palette.faint),
    };
    crate::ui::buttons::icon_slot(ring)
}

/// A status mark in the check's 16px slot: a loader, a check, or a failure.
fn outcome_mark(id: usize, outcome: &Outcome, palette: Palette) -> AnyElement {
    let icon = |name: Lucide, color: Hsla| Icon::new(name).size(px(14.)).text_color(color).into_any_element();
    let inner = match outcome {
        Outcome::Waiting => crate::motion::loader(("cookie-site-wait", id), px(14.), palette.muted).into_any_element(),
        Outcome::Copied(_) => icon(Lucide::Check, palette.status_running),
        Outcome::Failed => icon(Lucide::CircleAlert, palette.muted),
        Outcome::Nothing => icon(Lucide::Minus, palette.faint),
    };
    crate::ui::buttons::icon_slot(inner).into_any_element()
}

fn row(id: impl Into<ElementId>, palette: Palette) -> Stateful<Div> {
    h_flex()
        .id(id)
        .flex_none()
        .h(px(crate::tokens::ROW_HEIGHT))
        .px(px(8.))
        .gap(px(10.))
        .rounded(px(crate::tokens::ROW_RADIUS))
        .text_size(px(13.5))
        .text_color(palette.foreground)
}

fn meta(text: impl Into<SharedString>, palette: Palette) -> impl IntoElement {
    div()
        .flex_none()
        .text_size(px(12.))
        .text_color(palette.faint)
        .child(text.into())
}

fn group(label: &'static str, palette: Palette) -> impl IntoElement {
    div()
        .h(px(24.))
        .px(px(8.))
        .pb(px(4.))
        .flex()
        .items_end()
        .text_size(px(11.5))
        .text_color(palette.faint)
        .child(label)
}

fn list_box(palette: Palette) -> Div {
    v_flex()
        .p(px(4.))
        .rounded(px(crate::tokens::radius::CARD))
        .border_1()
        .border_color(palette.border)
}

fn note(text: impl Into<SharedString>, palette: Palette) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .text_size(px(12.))
        .text_color(palette.muted)
        .child(text.into())
}

#[path = "cookie_form_view.rs"]
mod view;
