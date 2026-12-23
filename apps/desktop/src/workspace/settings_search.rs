//! Settings search (`nexus_desktop_settings::search`), under the name the app has for it, and its tests.

pub(super) use nexus_desktop_settings::search::*;

#[cfg(test)]
mod tests {
    //! The Nexus app's cases (`settings-frame.test.ts`, "settings navigation"), on the shared registry.
    use super::super::SettingsSection;
    use super::super::settings_registry::{Dest, Visibility};
    use super::*;
    use crate::pages::PageId;

    fn all(query: &str) -> Vec<Hit> {
        search(query, &Visibility::all())
    }

    fn lands(query: &str) -> (Option<SettingsSection>, &'static str) {
        let hit = all(query)
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("nothing for {query:?}"));
        (hit.section, hit.label)
    }

    #[test]
    fn search_distinguishes_account_controls_on_mixed_settings_pages() {
        for label in ["Show when I'm online", "Codex routing", "Claude Code routing"] {
            let hit = all(label).into_iter().find(|hit| hit.label == label).expect(label);
            assert!(hit.requires_sign_in());
            assert!(hit.section.is_some_and(|section| !section.needs_account()));
        }
        for label in ["Text size", "Plan usage"] {
            let hit = all(label).into_iter().find(|hit| hit.label == label).expect(label);
            assert!(!hit.requires_sign_in());
        }
    }

    #[test]
    fn budgets_search_always_carries_the_native_limits_target() {
        for query in ["Budgets", "default person", "card usage limit", "team caps"] {
            let hits = search(query, &Visibility::all());
            let hit = hits.iter().find(|hit| hit.dest == Dest::Budgets).expect(query);
            assert_eq!(hit.section, Some(SettingsSection::Page(crate::pages::PageId::Usage)));
            assert_eq!(hit.anchor, Some("usage-limits"));
        }
        let hits = search("Usage", &Visibility::all());
        let usage = hits.iter().find(|hit| hit.dest == Dest::Usage).unwrap();
        assert_eq!(usage.anchor, None);
    }

    #[test]
    fn finds_a_setting_through_its_words_and_opens_its_section() {
        use SettingsSection as S;
        for (query, section, label) in [
            ("font", S::Appearance, "Text size"),
            ("dark mode", S::Appearance, "Theme"),
            ("alerts", S::Notifications, "Notifications"),
            ("hotkeys", S::Shortcuts, "Keyboard shortcuts"),
            ("SSH", S::Page(PageId::Servers), "Servers"),
            ("API key", S::ApiKeys, "API keys"),
            ("startup", S::Page(PageId::DesktopApp), "Open at login"),
            ("version", S::Page(PageId::DesktopApp), "Desktop updates"),
            ("automation", S::Page(PageId::Hooks), "Hooks"),
            ("setup", S::Page(PageId::Worktrees), "Project setup scripts"),
            ("branch prefix", S::Page(PageId::Worktrees), "Branch names"),
            ("codex routing", S::Page(PageId::Agents), "Codex routing"),
            ("MCP", S::Page(PageId::Mcp), "MCP servers"),
            ("connectors", S::Page(PageId::Connectors), "Connectors"),
            ("connected accounts", S::Page(PageId::Connectors), "Connectors"),
            ("skills", S::Page(PageId::Skills), "Skills"),
            ("default model", S::Page(PageId::Policy), "Chat default model"),
            ("web search", S::Page(PageId::Policy), "Web search"),
            ("BYOK", S::Page(PageId::Providers), "Providers"),
            ("pairing", S::Page(PageId::Devices), "Devices"),
            ("resume", S::Page(PageId::LocalSessions), "History"),
        ] {
            assert_eq!(lands(query), (Some(section), label), "{query}");
        }
    }

    #[test]
    fn service_names_find_connectors_without_requiring_repository_controls() {
        for visibility in [Visibility::all(), Visibility::default()] {
            for service in ["Linear", "GitHub", "Slack", "Jira", "Notion"] {
                assert!(
                    search(service, &visibility).iter().any(|hit| {
                        hit.section == Some(SettingsSection::Page(PageId::Connectors)) && hit.label == "Connectors"
                    }),
                    "{service} must lead to the connector manager"
                );
            }
        }
    }

    #[test]
    fn data_fields_open_general_and_unported_destinations_still_open_the_browser() {
        let hit = all("chat retention").into_iter().next().expect("retention");
        assert_eq!(
            (hit.dest, hit.section, hit.anchor),
            (
                Dest::Data,
                Some(SettingsSection::Page(PageId::General)),
                Some("retention-days")
            )
        );
        let sharing = all("sharing and pages").into_iter().next().expect("sharing");
        assert_eq!(
            (sharing.section, sharing.anchor),
            (Some(SettingsSection::Page(PageId::General)), Some("sharing-settings"))
        );
    }

    #[test]
    fn names_where_a_setting_lives_by_this_builds_rows_and_tabs() {
        assert_eq!(
            all("Gateway address").first().map(|hit| hit.breadcrumb.clone()),
            Some(vec!["This computer", "Gateway address"])
        );
        assert_eq!(
            all("BYOK").first().map(|hit| hit.breadcrumb.clone()),
            Some(vec!["Model access", "Providers"])
        );
    }

    #[test]
    fn privacy_search_opens_the_native_controls_including_for_personal_accounts() {
        let personal = Visibility {
            personal: true,
            ..Visibility::default()
        };
        for visibility in [&Visibility::all(), &personal] {
            for query in ["claude isolation", "outside access"] {
                assert!(
                    search(query, visibility)
                        .iter()
                        .any(|hit| hit.dest == Dest::Privacy
                            && hit.section == Some(SettingsSection::Page(PageId::Privacy))),
                    "{query}"
                );
            }
        }
    }

    #[test]
    fn leaves_out_what_this_account_cannot_open() {
        let member = Visibility::default();
        assert!(search("BYOK", &member).is_empty());
        // "invoice" is a spelling slip from Members' "invite"; Billing itself stays out.
        assert!(search("invoice", &member).iter().all(|hit| hit.dest != Dest::Billing));
        let personal = Visibility {
            personal: true,
            ..Visibility::default()
        };
        assert!(search("departments", &personal).is_empty());
        assert!(search("presence", &personal).is_empty());
        let managed = Visibility {
            managed_gateway: true,
            ..Visibility::all()
        };
        assert!(
            search("add a gateway", &managed)
                .iter()
                .all(|hit| hit.anchor != Some("add-gateway"))
        );
    }

    #[test]
    fn matches_words_in_any_order_and_normalizes_punctuation_case_and_accents() {
        for query in [" MODE  DARK ", "dark-mode", "DÁRK mode"] {
            assert_eq!(lands(query), (Some(SettingsSection::Appearance), "Theme"), "{query}");
        }
    }

    #[test]
    fn accepts_a_missing_letter_or_transposed_letters_when_nothing_matches_as_typed() {
        for query in ["gatewy", "gatweay"] {
            assert!(
                all(query)
                    .iter()
                    .any(|hit| hit.section == Some(SettingsSection::Page(PageId::Gateways))),
                "{query}"
            );
        }
        assert!(
            all("notificatons")
                .iter()
                .any(|hit| hit.section == Some(SettingsSection::Notifications))
        );
    }

    #[test]
    fn keeps_exact_results_ahead_of_spelling_suggestions() {
        let labels: Vec<&str> = all("font").iter().map(|hit| hit.label).collect();
        assert_eq!(labels, ["Text size"]);
    }

    #[test]
    fn returns_nothing_for_blank_queries_and_unrelated_words() {
        for query in ["", "   ", "unrelatedxyz", "zz", "💭"] {
            assert_eq!(all(query), Vec::new(), "{query:?}");
        }
    }

    #[test]
    fn near_bounds_the_edit_distance() {
        assert!(near("gatewy", "gateway"));
        assert!(near("gatweay", "gateway"));
        assert!(!near("gat", "gate"));
        assert!(!near("gtwy", "gateway"));
    }
}
