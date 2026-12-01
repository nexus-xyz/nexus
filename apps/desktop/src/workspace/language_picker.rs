//! Settings › Appearance › Language: one picker, the same height for three languages or forty. Closed, it shows the
//! choice, and for "Same as this computer" the language that gives. Open, a search field takes the keys: it finds a
//! language by its own name, its English name or its code. Each row names the language in itself first, so a person
//! who cannot read the current language still finds theirs. After a change, "Back to …" stays beside the picker in the
//! language just left, until Settings closes.

use crate::flex::{h_flex, v_flex};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::Icon;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::code_dock::{MenuTrigger as _, menu_box};
use super::settings_shell::RowStatus;
use super::{Workspace, menu_item_hover, picker_navigation};
use crate::i18n::{self, LANGUAGES, fold, language_matches, native_name, tr};
use crate::motion::{self, TweenExt as _};
use crate::palette::Palette;

/// The picker's width, closed and open.
const WIDTH: f32 = 320.;
/// A row: the name over its English name.
const ROW: f32 = 44.;
/// The rows that show before the list scrolls.
const ROWS: f32 = 6.;
/// How far the menu drops from under the picker as it opens.
const DROP: f32 = -4.;

/// A row of the menu: the computer's language (`None`), or a language this build ships.
pub(super) type Choice = Option<&'static str>;

/// The menu's state. The search field is made at each opening, so its placeholder is in the current language.
#[derive(Default)]
pub(super) struct Picker {
    open: bool,
    query: String,
    cursor: usize,
    search: Option<(Entity<InputState>, Subscription)>,
    scroll: ScrollHandle,
    /// After a change: the choice before it, and the language it showed, for "Back to …".
    back: Option<(Choice, &'static str)>,
}

/// The rows a search shows: "Same as this computer" first (`system` is its label in the current language), then the
/// languages by their own names. An empty search shows every row.
pub(super) fn rows(query: &str, system: &str) -> Vec<Choice> {
    let mut languages: Vec<_> = LANGUAGES
        .iter()
        .copied()
        .filter(|&language| language_matches(query, language))
        .collect();
    languages.sort_by_key(|&(_, native, _)| fold(native));
    let query = fold(query.trim());
    let computer = query.is_empty() || fold(system).contains(&query);
    computer
        .then_some(None)
        .into_iter()
        .chain(languages.into_iter().map(|(code, _, _)| Some(code)))
        .collect()
}

/// The saved choice as a row: a code this build does not ship follows the computer (`i18n::resolve`).
fn saved() -> Choice {
    let chosen = i18n::chosen()?;
    LANGUAGES
        .iter()
        .find(|&&(code, _, _)| code.eq_ignore_ascii_case(&chosen))
        .map(|&(code, _, _)| code)
}

impl Workspace {
    fn language_rows(&self) -> Vec<Choice> {
        rows(&self.settings.language.query, &tr("Same as this computer"))
    }

    fn open_language_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search languages")));
        let subscription = cx.subscribe_in(&search, window, |this, state, event: &InputEvent, window, cx| {
            if !this.settings.language.open {
                return;
            }
            match event {
                InputEvent::Change => {
                    let value = state.read(cx).value().to_string();
                    let picker = &mut this.settings.language;
                    if picker_navigation::query_changed(&mut picker.query, &value) {
                        picker.cursor = 0;
                        picker.scroll.set_offset(point(px(0.), px(0.)));
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.pick_language_at_cursor(window, cx),
                _ => {}
            }
        });
        search.update(cx, |state, cx| state.focus(window, cx));
        let cursor = rows("", &tr("Same as this computer"))
            .iter()
            .position(|&choice| choice == saved())
            .unwrap_or(0);
        let picker = &mut self.settings.language;
        picker.open = true;
        picker.query.clear();
        picker.cursor = cursor;
        picker.search = Some((search, subscription));
        picker.scroll = ScrollHandle::new();
        self.reveal_language_cursor();
        cx.notify();
    }

    pub(super) fn close_language_menu(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.settings.language.open) {
            cx.notify();
        }
    }

    /// Leaving Settings ends the visit: the menu closes and "Back to …" goes.
    pub(super) fn leave_language_setting(&mut self) {
        self.settings.language.open = false;
        self.settings.language.back = None;
    }

    /// Keep the cursor's row in sight. The computer's row sits above the list, outside its scroll.
    fn reveal_language_cursor(&mut self) {
        let computer = self.language_rows().first() == Some(&None);
        let picker = &self.settings.language;
        match picker.cursor.checked_sub(usize::from(computer)) {
            Some(ix) => picker.scroll.scroll_to_item(ix),
            None => picker.scroll.set_offset(point(px(0.), px(0.))),
        }
    }

    /// Up, Down, Enter and Esc while the menu is open, before its search field sees them.
    pub(super) fn language_menu_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mods = key.modifiers;
        if !self.settings.language.open || mods.alt || mods.shift || mods.control || mods.platform {
            return false;
        }
        match key.key.as_str() {
            "escape" => self.close_language_menu(cx),
            "up" | "down" => {
                let count = self.language_rows().len();
                let picker = &mut self.settings.language;
                picker.cursor = picker_navigation::step(picker.cursor, count, key.key == "down");
                self.reveal_language_cursor();
                cx.notify();
            }
            "enter" => self.pick_language_at_cursor(window, cx),
            _ => return false,
        }
        cx.stop_propagation();
        true
    }

    fn pick_language_at_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings.language.open {
            return;
        }
        let rows = self.language_rows();
        let cursor = picker_navigation::clamp(self.settings.language.cursor, rows.len());
        if let Some(&choice) = rows.get(cursor) {
            self.pick_language(choice, window, cx);
        }
    }

    /// Save `choice` and redraw in it. "Back to …" offers the language just left, when the change shows one.
    fn pick_language(&mut self, choice: Choice, _: &mut Window, cx: &mut Context<Self>) {
        self.close_language_menu(cx);
        let (before, shown) = (saved(), i18n::current());
        if before == choice && i18n::chosen().is_some() == choice.is_some() {
            return;
        }
        let status = match i18n::set(choice, cx) {
            Ok(()) => {
                self.settings.language.back = (i18n::current() != shown).then_some((before, shown));
                RowStatus::Saved(std::time::Instant::now())
            }
            Err(error) => RowStatus::Failed(format!("{} {error}", tr("Not changed.")).into()),
        };
        self.set_row_status("language", status, cx);
    }

    fn go_back_language(&mut self, cx: &mut Context<Self>) {
        let Some((before, _)) = self.settings.language.back.take() else {
            return;
        };
        let status = match i18n::set(before, cx) {
            Ok(()) => RowStatus::Saved(std::time::Instant::now()),
            Err(error) => RowStatus::Failed(format!("{} {error}", tr("Not changed.")).into()),
        };
        self.set_row_status("language", status, cx);
    }

    /// The closed picker, the menu under it while open, and "Back to …" after a change.
    pub(super) fn render_language_picker(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let open = self.settings.language.open;
        let choice = saved();
        let value = match choice {
            Some(code) => h_flex().child(native_name(code).to_string()),
            None => h_flex().gap(px(5.)).child(tr("Same as this computer")).child(
                div()
                    .text_color(palette.faint)
                    .child(format!("· {}", native_name(i18n::system_language()))),
            ),
        };
        let trigger = crate::pages::ui::focusable(h_flex().id("language-picker"), palette)
            .debug_selector(|| "language-picker".into())
            .w(px(WIDTH))
            .max_w_full()
            .h(px(crate::pages::ui::CONTROL_HEIGHT + 4.))
            .pl(px(12.))
            .pr(px(10.))
            .gap(px(8.))
            .rounded(px(crate::tokens::radius::CONTROL))
            .bg(palette.hover)
            .text_size(px(13.))
            .text_color(palette.foreground)
            .cursor_pointer()
            .hover(|style| style.bg(palette.selected))
            .when(open, |trigger| trigger.bg(palette.selected))
            .child(div().flex_1().min_w(px(0.)).truncate().child(value))
            .child(
                Icon::new(Lucide::ChevronDown)
                    .size(px(14.))
                    .text_color(palette.icon)
                    .with_tween(
                        "language-picker-chevron",
                        if open { 1. } else { 0. },
                        motion::Tween::new(motion::COLLAPSE, motion::ease_out),
                        |icon, turn| icon.rotate(radians(std::f32::consts::PI * turn)),
                    ),
            )
            .menu_trigger(
                open,
                cx,
                |this: &Workspace| this.settings.language.open,
                |this, window, cx| {
                    if this.settings.language.open {
                        this.close_language_menu(cx);
                    } else {
                        this.open_language_menu(window, cx);
                    }
                },
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if !this.settings.language.open && matches!(event.keystroke.key.as_str(), "enter" | "space" | "down") {
                    cx.stop_propagation();
                    this.open_language_menu(window, cx);
                }
            }));
        let picker = div().relative().flex_none().child(trigger).when_some(
            motion::presence("language-menu", open, cx),
            |frame, phase| {
                let menu = phase.menu("language-menu", DROP, self.render_language_menu(palette, cx));
                frame.child(
                    div().absolute().top_full().left_0().child(
                        deferred(
                            anchored()
                                .offset(point(px(0.), px(6.)))
                                .snap_to_window_with_margin(px(12.))
                                .child(menu),
                        )
                        .with_priority(1),
                    ),
                )
            },
        );
        h_flex()
            .gap(px(10.))
            .flex_wrap()
            .child(picker)
            .children(self.render_language_back(palette, cx))
    }

    /// "Back to …", in the language just left: a person who picked a language they cannot read still reads the way
    /// back. It fades in where it appears (`motion::fade_in`).
    fn render_language_back(&self, palette: Palette, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (_, shown) = self.settings.language.back?;
        let text = i18n::tr_in(shown, i18n::BACK_TO).replace("{language}", native_name(shown));
        let link = div()
            .id("language-back")
            .debug_selector(|| "language-back".into())
            .text_size(px(13.))
            .text_color(palette.muted)
            .underline()
            .cursor_pointer()
            .hover(|style| style.text_color(palette.foreground))
            .child(text)
            .on_click(cx.listener(|this, _, _, cx| this.go_back_language(cx)));
        Some(motion::fade_in(
            link,
            SharedString::from(format!("language-back-{shown}")),
        ))
    }

    fn render_language_menu(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let picker = &self.settings.language;
        let rows = self.language_rows();
        let picked = saved();
        let cursor = picker_navigation::clamp(picker.cursor, rows.len());
        let computer = rows.first() == Some(&None);
        let search = picker.search.as_ref().map(|(search, _)| search.clone());
        let mut menu = menu_box("language-menu-box", WIDTH, palette)
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| this.close_language_menu(cx)))
            .child(
                h_flex()
                    .flex_none()
                    .h(px(34.))
                    .mb(px(2.))
                    .px(px(10.))
                    .gap(px(8.))
                    .rounded(px(crate::tokens::ROW_RADIUS))
                    .bg(palette.hover)
                    .child(Icon::new(Lucide::Search).size(px(14.)).text_color(palette.faint))
                    .children(search.map(|search| {
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(Input::new(&search).appearance(false).text_size(px(13.)))
                    })),
            );
        if rows.is_empty() {
            let query = picker.query.trim().to_string();
            return menu.child(
                div()
                    .px(px(10.))
                    .py(px(12.))
                    .text_size(px(13.))
                    .text_color(palette.muted)
                    .child(tr("No language matches “{query}”.").replace("{query}", &query)),
            );
        }
        if computer {
            let hint = tr("{language}, from your system").replace("{language}", native_name(i18n::system_language()));
            menu = menu
                .child(self.language_row(0, None, hint.into(), picked.is_none(), cursor == 0, palette, cx))
                .when(rows.len() > 1, |menu| {
                    menu.child(div().flex_none().h(px(1.)).mx(px(6.)).my(px(4.)).bg(palette.border))
                });
        }
        let first = usize::from(computer);
        let list = v_flex()
            .id("language-menu-list")
            .max_h(px(ROW * ROWS))
            .overflow_y_scroll()
            .track_scroll(&picker.scroll)
            .children(rows.iter().enumerate().skip(first).map(|(ix, &choice)| {
                let english = LANGUAGES
                    .iter()
                    .find(|&&(code, _, _)| Some(code) == choice)
                    .map_or("", |&(_, _, english)| english);
                self.language_row(ix, choice, english.into(), picked == choice, cursor == ix, palette, cx)
            }));
        menu.child(list)
    }

    /// A row: a check on the saved choice, the name in itself over a hint, and the code at the right.
    #[allow(clippy::too_many_arguments)]
    fn language_row(
        &self,
        ix: usize,
        choice: Choice,
        hint: SharedString,
        picked: bool,
        active: bool,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let name: SharedString = match choice {
            Some(code) => native_name(code).to_string().into(),
            None => tr("Same as this computer"),
        };
        h_flex()
            .id(("language-row", ix))
            .flex_none()
            .h(px(ROW))
            .px(px(10.))
            .gap(px(10.))
            .rounded(px(crate::tokens::ROW_RADIUS))
            .cursor_pointer()
            .hover(|style| menu_item_hover(style, palette))
            .when(active, |row| row.bg(palette.menu_hover))
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                if this.settings.language.cursor != ix {
                    this.settings.language.cursor = ix;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.pick_language(choice, window, cx)))
            .child(div().flex_none().size(px(14.)).when(picked, |slot| {
                slot.child(Icon::new(Lucide::Check).size(px(14.)).text_color(palette.foreground))
            }))
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(0.))
                    .child(div().text_size(px(13.5)).truncate().child(name))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(palette.muted)
                            .truncate()
                            .child(hint),
                    ),
            )
            .when_some(choice, |row, code| {
                row.child(
                    div()
                        .flex_none()
                        .font_family(crate::pages::ui::MONO)
                        .text_size(px(11.5))
                        .text_color(palette.faint)
                        .child(code),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{Choice, rows};
    use core::prelude::v1::test;

    #[test]
    fn the_computers_language_comes_first_then_each_by_its_own_name() {
        assert_eq!(
            rows("", "Same as this computer"),
            [None, Some("en"), Some("es"), Some("pt-BR")]
        );
    }

    #[test]
    fn a_search_keeps_the_languages_it_finds() {
        assert_eq!(rows("port", "Same as this computer"), [Some("pt-BR")]);
        assert_eq!(rows("SPANISH", "Same as this computer"), [Some("es")]);
        assert_eq!(rows("klingon", "Same as this computer"), Vec::<Choice>::new());
    }

    #[test]
    fn the_computers_row_answers_to_its_own_label() {
        assert_eq!(rows("same", "Same as this computer"), [None]);
        assert_eq!(rows("igual", "Igual que esta computadora"), [None]);
        assert_eq!(rows("computer", "Igual que esta computadora"), Vec::<Choice>::new());
    }
}
