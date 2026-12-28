//! The rows of Settings' list in the browser: the pages of Desktop's map that a browser can open, for the person who is
//! signed in. This app draws Preferences; nexus.inc draws the others.

use nexus_client_core::account::Account;
use nexus_desktop_settings::map::{Dest, Part, Visibility, layout};

/// Where a row leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// This app draws it.
    Here,
    /// nexus.inc's page, below the organization's address.
    Nexus(&'static str),
}

/// Where `dest` is, None for one that only an app on a computer has, or that nexus.inc has no page for.
fn place(dest: Dest) -> Option<Place> {
    Some(match dest {
        Dest::Preferences => Place::Here,
        Dest::Integrations => Place::Nexus("settings/connectors"),
        Dest::Slack => Place::Nexus("settings/connectors/slack"),
        Dest::Teams => Place::Nexus("settings/teams"),
        Dest::Providers => Place::Nexus("settings/providers"),
        Dest::Budgets => Place::Nexus("settings/budgets"),
        Dest::Design => Place::Nexus("settings/design-systems"),
        Dest::Data => Place::Nexus("settings/data"),
        Dest::ApiKeys => Place::Nexus("settings/api-keys"),
        Dest::Devices => Place::Nexus("settings/devices"),
        Dest::Referrals => Place::Nexus("referrals"),
        Dest::General => Place::Nexus("settings/general"),
        Dest::Members => Place::Nexus("settings/members"),
        Dest::Policy => Place::Nexus("settings/model-policy"),
        Dest::CloudPolicy => Place::Nexus("settings/cloud-policy"),
        Dest::Skills => Place::Nexus("skills"),
        Dest::Repositories => Place::Nexus("settings/repositories"),
        Dest::Usage => Place::Nexus("usage"),
        Dest::Billing => Place::Nexus("settings/billing"),
        Dest::Audit => Place::Nexus("settings/audit"),
        _ => return None,
    })
}

/// The list of `account`, in Desktop's order. Desktop folds some pages under another's row, as Billing under Usage; here
/// each has a row of its own, after that one. Nobody known yet: what everyone has.
pub(crate) fn rows(account: Option<&Account>) -> Vec<(Part, Vec<(Dest, Place)>)> {
    let permissions = account
        .map(|account| account.permissions.as_slice())
        .unwrap_or_default();
    let visibility = Visibility::of(permissions, account.is_some_and(Account::personal), true);
    let held = |row: Dest| {
        let others = Dest::ALL
            .into_iter()
            .filter(move |dest| *dest != row && dest.row() == row);
        std::iter::once(row).chain(others)
    };
    layout(&Visibility::all())
        .into_iter()
        .map(|(part, rows)| {
            let pages = rows.into_iter().flat_map(held).filter(|dest| dest.visible(&visibility));
            (part, pages.filter_map(|dest| Some((dest, place(dest)?))).collect())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn listed(account: &serde_json::Value) -> Vec<Vec<&'static str>> {
        let account: Account = serde_json::from_value(account.clone()).expect("an account");
        rows(Some(&account))
            .into_iter()
            .map(|(_, rows)| rows.into_iter().map(|(dest, _)| dest.title()).collect())
            .collect()
    }

    #[test]
    fn a_member_sees_what_everyone_has_and_an_owner_the_rest() {
        let mut account = json!({ "user": null, "tenant": { "kind": "company" }, "role": "member" });
        let member = listed(&account);
        assert_eq!(member[0], ["Preferences", "Integrations", "API keys", "Devices"]);
        for page in [
            "General",
            "Data",
            "People",
            "Teams",
            "Model access",
            "Budgets",
            "Audit log",
        ] {
            assert!(member[1].contains(&page), "{page} is in {:?}", member[1]);
        }
        let kept = ["Usage", "Billing", "Slack", "Providers"];
        assert!(!kept.iter().any(|page| member[1].contains(page)), "{:?}", member[1]);
        account["permissions"] = json!([
            "org.billing",
            "spend.read_all",
            "chat_apps.manage",
            "provider_keys.manage"
        ]);
        let owner = listed(&account);
        assert!(kept.iter().all(|page| owner[1].contains(page)), "{:?}", owner[1]);
    }

    #[test]
    fn a_personal_account_has_no_people() {
        let account = json!({ "user": null, "tenant": { "kind": "personal" } });
        assert!(!listed(&account).concat().contains(&"People"));
    }

    #[test]
    fn the_list_is_there_before_the_account_is_known() {
        let first = rows(None);
        assert_eq!(first[0].1[0], (Dest::Preferences, Place::Here));
    }
}
