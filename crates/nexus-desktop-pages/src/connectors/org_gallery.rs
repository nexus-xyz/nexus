//! The cards behind the organization's gallery and its drawer. Only the organization's accounts reach them.

use super::*;

impl ConnectorsPage {
    /// Whether a read that the cards need is still on its way.
    pub(super) fn org_waiting(&self) -> bool {
        matches!(self.me, Load::Loading)
            || matches!(self.catalog, Load::Loading)
            || matches!(self.connections, Load::Loading)
            || matches!(self.availability, Some(Load::Loading))
    }

    /// Empty until the reads answer, and for anyone but an owner or admin.
    pub(super) fn org_groups(&self) -> Vec<(Group, Vec<Card>)> {
        let (false, Load::Ready(rights), Load::Ready(catalog)) = (self.org_waiting(), &self.me, &self.catalog) else {
            return Vec::new();
        };
        if !rights.manage {
            return Vec::new();
        }
        // A person's own account never shows on this page.
        let connections: Vec<Connection> = match &self.connections {
            Load::Ready(list) => list.iter().filter(|item| item.scope == "org").cloned().collect(),
            _ => Vec::new(),
        };
        let availability = match &self.availability {
            Some(Load::Ready(list)) => Some(list.as_slice()),
            _ => None,
        };
        group_cards(catalog, &connections, availability, *rights)
    }

    /// The open connector for the drawer. `None`: it is gone. `Some(None)`: the organization's page is reloading,
    /// which keeps the drawer open, as after a saved change.
    pub(super) fn drawer_card(&self, name: &str) -> Option<Option<(Card, Rights)>> {
        if self.side == Side::Org && self.org_waiting() {
            return Some(None);
        }
        let named = |card: &&Card| card.connector.name == name;
        let card = match self.side {
            Side::Mine => self
                .gallery
                .shelves
                .iter()
                .flat_map(|(_, cards)| cards)
                .find(named)
                .cloned(),
            Side::Org => self
                .org_groups()
                .iter()
                .flat_map(|(_, cards)| cards)
                .find(named)
                .cloned(),
        }?;
        match &self.me {
            Load::Ready(rights) => Some(Some((card, *rights))),
            _ => None,
        }
    }
}
