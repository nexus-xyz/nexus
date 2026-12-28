//! Search and filter both catalogs, after the access checks in `mine_shelves` and `group_cards`.

use super::*;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Tab {
    #[default]
    All,
    Connected,
    Discover,
    On,
    Off,
    Preview,
}

impl Tab {
    fn includes(self, shelf: Shelf) -> bool {
        match self {
            Self::All => true,
            Self::Connected => shelf == Shelf::Connected,
            Self::Discover => !matches!(shelf, Shelf::Connected | Shelf::Preview),
            Self::Preview => shelf == Shelf::Preview,
            Self::On | Self::Off => false,
        }
    }

    fn includes_group(self, group: Group) -> bool {
        match self {
            Self::All => true,
            Self::On => group == Group::On,
            Self::Off => group == Group::Off,
            Self::Preview => group == Group::Preview,
            Self::Connected | Self::Discover => false,
        }
    }
}

#[derive(Default)]
pub(super) struct Gallery {
    pub(super) shelves: Rc<Vec<(Shelf, Vec<Card>)>>,
    categories: Vec<String>,
    category: Option<String>,
    tab: Tab,
}

impl Gallery {
    fn replace(&mut self, shelves: Vec<(Shelf, Vec<Card>)>) {
        let cards = shelves.iter().flat_map(|(_, cards)| cards);
        self.offer_categories(cards.map(|card| &card.connector));
        self.shelves = Rc::new(shelves);
    }

    fn offer_categories<'a>(&mut self, connectors: impl Iterator<Item = &'a Connector>) {
        let mut choices = BTreeMap::new();
        for category in connectors.filter_map(|connector| connector.category.as_ref()) {
            choices
                .entry(category.to_lowercase())
                .or_insert_with(|| category.clone());
        }
        self.category = self
            .category
            .as_ref()
            .and_then(|value| choices.get(&value.to_lowercase()).cloned());
        self.categories = choices.into_values().collect();
    }

    pub(super) fn filtered(&self) -> bool {
        self.tab != Tab::All || self.category.is_some()
    }

    pub(super) fn matches(&self, shelf: Shelf, card: &Card, query: &str) -> bool {
        self.tab.includes(shelf) && self.narrows(card, query)
    }

    pub(super) fn matches_group(&self, group: Group, card: &Card, query: &str) -> bool {
        self.tab.includes_group(group) && self.narrows(card, query)
    }

    fn narrows(&self, card: &Card, query: &str) -> bool {
        self.category.as_ref().is_none_or(|wanted| {
            card.connector
                .category
                .as_ref()
                .is_some_and(|category| category.to_lowercase() == wanted.to_lowercase())
        }) && matches_filter(card, query)
    }
}

impl ConnectorsPage {
    /// Sort once when the account or catalog changes, not on each frame or keystroke.
    pub(super) fn update_gallery(&mut self) {
        if self.side == Side::Org {
            if let Load::Ready(catalog) = &self.catalog {
                self.gallery.offer_categories(catalog.iter());
            }
            return;
        }
        let (Load::Ready(rights), Load::Ready(catalog)) = (&self.me, &self.catalog) else {
            return;
        };
        let accounts = match &self.connections {
            Load::Ready(accounts) if rights.own => accounts.as_slice(),
            _ => &[],
        };
        self.gallery.replace(mine_shelves(catalog, accounts, *rights));
    }

    pub(super) fn open_result(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.filter.read(cx).value();
        if query.trim().is_empty()
            || !matches!(self.me, Load::Ready(_))
            || !matches!(self.catalog, Load::Ready(_))
            || !matches!(self.connections, Load::Ready(_))
        {
            return;
        }
        let found = match self.side {
            Side::Mine => self.gallery.shelves.iter().find_map(|(shelf, cards)| {
                let card = cards.iter().find(|card| self.gallery.matches(*shelf, card, &query))?;
                Some((shelf.folds().then(|| shelf.title()), card.clone()))
            }),
            Side::Org => self.org_groups().iter().find_map(|(group, cards)| {
                let card = cards
                    .iter()
                    .find(|card| self.gallery.matches_group(*group, card, &query))?;
                let title = GROUPS.iter().find(|(id, _, _)| id == group).map(|(_, title, _)| *title);
                Some((title.filter(|_| group.folds()), card.clone()))
            }),
        };
        let Some((folded, card)) = found else { return };
        if let Some(title) = folded
            && !self.unfolded.contains(&title)
        {
            self.unfolded.push(title);
            cx.notify();
        }
        if self.open.as_ref() != Some(&card.connector.name) {
            self.toggle(&card, window, cx);
        }
    }

    pub(super) fn render_filters(&self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let compact = self.columns == 1;
        let mut tabs = h_flex().flex_wrap().gap(px(2.)).when(compact, |row| row.w_full());
        let middle = match self.side {
            Side::Mine => [(Tab::Connected, "Connected"), (Tab::Discover, "Discover")],
            Side::Org => [(Tab::On, "On"), (Tab::Off, "Off")],
        };
        let choices = [(Tab::All, "All"), middle[0], middle[1], (Tab::Preview, "Preview")];
        for (ix, (tab, label)) in choices.into_iter().enumerate() {
            let selected = self.gallery.tab == tab;
            tabs = tabs.child(
                ui::focusable(h_flex().id(("connector-tab", ix)), palette)
                    .h(px(36.))
                    .px(px(if compact { 5. } else { 9. }))
                    .rounded(px(crate::tokens::ROW_RADIUS))
                    .text_size(px(if compact { 12. } else { 13. }))
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .text_color(palette.muted)
                    .hover(|style| style.bg(palette.hover).text_color(palette.strong))
                    .when(selected, |item| item.bg(palette.selected).text_color(palette.strong))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.gallery.tab = tab;
                        cx.notify();
                    })),
            );
        }
        if self.gallery.categories.is_empty() {
            return tabs;
        }
        let page = cx.weak_entity();
        let categories = self.gallery.categories.clone();
        let selected = self.gallery.category.clone();
        tabs.child(
            Button::new("connector-categories")
                .ghost()
                .h(px(36.))
                .rounded(px(crate::tokens::radius::CARD))
                .border_1()
                .border_color(palette.border)
                .map(|button| {
                    let label = selected.clone().unwrap_or_else(|| "Categories".into());
                    if compact {
                        button
                            .ml_auto()
                            .w(px(36.))
                            .icon(Lucide::ListFilter)
                            .tooltip(label)
                            .when(selected.is_some(), |button| button.bg(palette.selected))
                    } else {
                        button.ml(px(6.)).max_w(px(164.)).dropdown_caret(true).label(label)
                    }
                })
                .dropdown_menu(move |mut menu, _, _| {
                    for choice in std::iter::once(None).chain(categories.iter().map(Some)) {
                        let page = page.clone();
                        let category = choice.cloned();
                        menu = menu.item(
                            PopupMenuItem::new(category.clone().unwrap_or_else(|| "All categories".into()))
                                .checked(category == selected)
                                .on_click(move |_, _, cx| {
                                    page.update(cx, |this, cx| {
                                        this.gallery.category = category.clone();
                                        cx.notify();
                                    })
                                    .ok();
                                }),
                        );
                    }
                    menu
                }),
        )
    }

    pub(super) fn no_matches(&self, palette: Palette, cx: &mut Context<Self>) -> Div {
        ui::empty("No matching connectors", "Try another search or filter.", palette).child(
            ui::button("connectors-clear", "Show all connectors", palette).on_click(cx.listener(
                |this, _, window, cx| {
                    this.gallery.tab = Tab::All;
                    this.gallery.category = None;
                    this.filter.update(cx, |input, cx| {
                        input.set_value("", window, cx);
                        input.focus(window, cx);
                    });
                    cx.notify();
                },
            )),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn categories_and_status_only_narrow_the_visible_shelves() {
        let catalog = parse_connectors(&json!({"connectors":[
            {"name":"one", "category":"Files", "connects":["user"]},
            {"name":"two", "category":"files", "usable":false},
            {"name":"three", "category":"Hidden", "offered":false}
        ]}));
        let accounts = parse_connections(&json!({"connections":[{"connector":"one","scope":"user","account":"a"}]}));
        let mut gallery = Gallery::default();
        gallery.replace(mine_shelves(
            &catalog,
            &accounts,
            Rights {
                own: true,
                manage: false,
            },
        ));
        assert_eq!(gallery.categories, ["Files"]);
        gallery.category = Some("Files".into());
        gallery.tab = Tab::Discover;
        let shelves = gallery.shelves.clone();
        assert!(!gallery.matches(shelves[0].0, &shelves[0].1[0], "one"));
        assert!(gallery.matches(shelves[1].0, &shelves[1].1[0], "two"));
        assert!(!gallery.matches(shelves[1].0, &shelves[1].1[0], "one"));
        gallery.replace(Vec::new());
        assert!(gallery.category.is_none());
    }

    #[test]
    fn organization_tabs_follow_the_group_headings() {
        let catalog = parse_connectors(&json!({"connectors":[{"name":"one"}]}));
        let rights = Rights {
            own: true,
            manage: true,
        };
        let card = card(&catalog[0], &[], None, rights);
        let mut gallery = Gallery::default();
        for (tab, group) in [
            (Tab::On, Group::On),
            (Tab::Off, Group::Off),
            (Tab::Preview, Group::Preview),
        ] {
            gallery.tab = tab;
            for other in [Group::On, Group::Off, Group::Preview, Group::Unknown] {
                assert_eq!(gallery.matches_group(other, &card, ""), other == group);
            }
        }
        gallery.tab = Tab::All;
        assert!(gallery.matches_group(Group::Unknown, &card, "one"));
    }
}
