//! Settings' map (`nexus_desktop_settings::map`), under the name the app has for it, and its tests against the app's
//! pages and the Nexus web app's own registry.

pub(super) use nexus_desktop_settings::map::*;

/// What `account` sees in Settings.
pub(super) fn sees(account: Option<&crate::gateway::Account>, managed_gateway: bool) -> Visibility {
    match account {
        Some(account) => Visibility::of(&account.permissions, account.personal, managed_gateway),
        None => Visibility::of(&[], false, managed_gateway),
    }
}

#[cfg(test)]
mod tests {
    use super::SettingsSection as S;
    use super::*;
    use crate::pages::PageExt as _;
    use crate::pages::PageId;
    use crate::pages::assistant_views::Part as AssistantPart;

    /// Settings › Privacy labels its account links with the same resolver the Settings navigation uses, through the
    /// hook `main` installs (`pages::install_settings_resolver`).
    #[test]
    fn account_link_labels_follow_the_same_native_resolver_as_navigation() {
        crate::pages::install_settings_resolver(crate::workspace::settings_path_is_native);
        for path in crate::pages::admin_account_link_paths() {
            assert!(resolve(path).is_some(), "{path} must open its native settings page");
            assert!(
                crate::pages::settings_path_is_native(path),
                "{path} must use the native navigation row"
            );
        }
    }

    /// The map says which sections need an account; the pages here must ask for one in the same cases.
    #[test]
    fn a_page_needs_an_account_where_the_map_says_so() {
        for id in PageId::ALL {
            let page = !id.is_native() || id.builder().needs_account();
            assert_eq!(S::Page(id).needs_account(), page, "{id:?}");
        }
    }

    /// Rows this build draws that the Nexus app's nav does not list as its own entries.
    fn only_here(dest: Dest) -> bool {
        matches!(
            dest,
            Dest::Account
                | Dest::Assistant
                | Dest::Slack
                | Dest::ConnectorRules
                | Dest::LocalProviders
                | Dest::Developer
                | Dest::KeepAwake
                | Dest::Schedules
                | Dest::CloudMachines
                | Dest::CloudPolicy
                | Dest::Installed
        )
    }

    /// The Nexus web app's settings registry, as written: a copy of its `settings-navigation.ts`
    /// (`fixtures/settings-navigation.ts`). Refresh it when the web's registry changes.
    fn registry_source() -> String {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/settings-navigation.ts");
        std::fs::read_to_string(path).unwrap_or_else(|error| panic!("read {path}: {error}"))
    }

    /// Every quoted string right after `marker` in `source`, in order.
    fn quoted_after(source: &str, marker: &str) -> Vec<String> {
        source
            .match_indices(marker)
            .filter_map(|(at, _)| {
                let rest = source[at + marker.len()..].strip_prefix('"')?;
                rest.split_once('"').map(|(value, _)| value.to_string())
            })
            .collect()
    }

    /// The `settingsNav` function's body, without the search code after it.
    fn nav_source() -> String {
        let source = registry_source();
        let start = source.find("export function settingsNav").expect("settingsNav");
        let end = source[start..]
            .find("export function settingsKicker")
            .expect("settingsKicker")
            + start;
        source[start..end].to_string()
    }

    #[test]
    fn destinations_match_the_nexus_desktop_registry_in_order() {
        let source = nav_source();
        // `entry("slug", "Label", …`: each destination, in the nav's order.
        let theirs: Vec<(String, String)> = source
            .match_indices("entry(\"")
            .map(|(at, _)| {
                let rest = &source[at + 7..];
                let (slug, after) = rest.split_once("\", \"").expect("a label after the slug");
                (slug.to_string(), after.split_once('"').expect("label").0.to_string())
            })
            // The web's `connectors` row is Nexus UI's browser twin of `integrations`, not shown on desktop. Its
            // `overview` row is the Gateway home the web sidebar dropped; desktop keeps Overview
            // as a place of its own (`pages/`). Its `assistant` row is Nexus UI's Personality page, shown
            // only with `NEXUS_UI_ASSISTANT_SETTINGS`; this build's Assistant row opens the Assistant's own views.
            // Developer apps belongs to Nexus UI, which discovers support through its developer-clients query.
            .filter(|(slug, _)| !matches!(slug.as_str(), "connectors" | "overview" | "assistant" | "developer"))
            .collect();
        // The two Assistant rows open different pages, so their places and fields differ by design.
        let ours: Vec<(String, String)> = Dest::ALL
            .into_iter()
            // Slack is a nav row here, and a row on the Nexus app's Integrations page there. The
            // organization's connector rules are a row here and part of the Nexus app's connectors page.
            .filter(|dest| !only_here(*dest))
            .map(|dest| (dest.slug().to_string(), dest.label().to_string()))
            .collect();
        assert_eq!(ours, theirs);
    }

    #[test]
    fn groups_match_the_nexus_desktop_registry() {
        let source = nav_source();
        let ids = quoted_after(&source, "id: ");
        let ours: Vec<String> = Group::ALL
            .iter()
            .map(|group| format!("{group:?}").to_lowercase())
            .collect();
        assert_eq!(ours, ids);
        for group in Group::ALL.into_iter().filter(|group| *group != Group::Global) {
            assert!(
                source.contains(&format!("label: \"{}\", part: \"account\"", group.label())),
                "{group:?}"
            );
        }
        // Each destination sits in the group that holds it there.
        for dest in Dest::ALL.into_iter().filter(|dest| !only_here(*dest)) {
            let at = source.find(&format!("entry(\"{}\"", dest.slug())).expect("entry");
            let group_at = source[..at].rfind("id: \"").expect("group");
            let id = source[group_at + 5..].split('"').next().unwrap_or_default();
            assert_eq!(id, format!("{:?}", dest.group()).to_lowercase(), "{dest:?}");
        }
    }

    /// Fields managed by this app.
    const ONLY_HERE: &[&str] = &[
        "transparency",
        "language",
        "shared-memory",
        "subsessions",
        "commit-co-author",
        "watch-notice-limit",
        "minimal-composer",
        "pin-prompt",
        "found-setting",
        "show-team",
        "new-design",
        "new-session-section",
        "import-setup",
        "browse",
    ];

    #[test]
    fn fields_aliases_and_keywords_match_the_nexus_desktop_registry() {
        let source = nav_source();
        // This build's Assistant fields are its own views; the web row's are its Personality page's.
        for dest in Dest::ALL.into_iter().filter(|dest| *dest != Dest::Assistant) {
            let Some(start) = source.find(&format!("entry(\"{}\"", dest.slug())) else {
                continue;
            };
            let end = Dest::ALL
                .iter()
                .filter_map(|other| source.find(&format!("entry(\"{}\"", other.slug())))
                .filter(|at| *at > start)
                .min()
                .unwrap_or(source.len());
            let body = &source[start..end];
            let fields: Vec<Field> = dest
                .fields(&Visibility::all())
                .into_iter()
                .filter(|field| !ONLY_HERE.contains(&field.anchor))
                .collect();
            let ours: Vec<String> = fields.iter().map(|field| field.anchor.to_string()).collect();
            assert_eq!(ours, quoted_after(body, "anchor: "), "{dest:?}'s fields");
            for field in fields {
                assert!(
                    body.contains(&format!("label: \"{}\"", field.label)),
                    "{dest:?}'s {} label",
                    field.anchor
                );
                for keyword in field.keywords {
                    assert!(
                        body.contains(&format!("\"{keyword}\"")),
                        "{dest:?} {} {keyword}",
                        field.anchor
                    );
                }
            }
            for also in dest.also() {
                assert!(body.contains(&format!("\"{also}\"")), "{dest:?} also {also}");
            }
            for keyword in dest.keywords() {
                assert!(body.contains(&format!("\"{keyword}\"")), "{dest:?} keyword {keyword}");
            }
        }
    }

    #[test]
    fn visibility_follows_the_account_as_the_nexus_app_does() {
        let rows =
            |visibility: &Visibility| -> Vec<Dest> { nav(visibility).into_iter().flat_map(|(_, rows)| rows).collect() };
        let all = rows(&Visibility::all());
        assert!(all.contains(&Dest::Members) && all.contains(&Dest::Billing) && all.contains(&Dest::Slack));
        assert!(!all.contains(&Dest::Account));

        // A personal account has no People. A member without the permissions sees no Providers, Slack, Referrals or
        // Billing.
        let personal = Visibility {
            personal: true,
            ..Visibility::default()
        };
        let groups: Vec<Group> = nav(&personal).into_iter().map(|(group, _)| group).collect();
        assert!(!groups.contains(&Group::People));
        let member = rows(&Visibility::default());
        for hidden in [
            Dest::Providers,
            Dest::Slack,
            Dest::Referrals,
            Dest::Billing,
            Dest::Usage,
            Dest::ConnectorRules,
        ] {
            assert!(!member.contains(&hidden), "{hidden:?}");
        }
        // Everyone keeps their own Integrations; only owners and admins get the organization's Integrations, in the
        // organization's part of this build's nav.
        assert!(member.contains(&Dest::Integrations));
        assert!(all.contains(&Dest::ConnectorRules));
        let parts = layout(&Visibility::all());
        let part_of = |dest: Dest| {
            parts
                .iter()
                .find(|(_, rows)| rows.contains(&dest))
                .map(|(part, _)| *part)
        };
        assert_eq!(part_of(Dest::Integrations), Some(Part::You));
        assert_eq!(part_of(Dest::ConnectorRules), Some(Part::Org));
        assert_eq!(Dest::Integrations.row_title(), "Integrations");
        assert_eq!(Dest::ConnectorRules.row_title(), "Integrations and Slack");
        assert!(
            Dest::Preferences
                .fields(&personal)
                .iter()
                .all(|field| field.anchor != "show-online")
        );

        // A locked Gateway offers no "Add a Gateway".
        let managed = Visibility {
            managed_gateway: true,
            ..Visibility::all()
        };
        assert!(
            Dest::Computer
                .fields(&managed)
                .iter()
                .all(|field| field.anchor != "add-gateway")
        );
    }

    #[test]
    fn gateway_permissions_drive_visibility_instead_of_role_names() {
        for role in ["owner", "admin", "member"] {
            let mut me = serde_json::json!({"tenant":{"id":"test", "kind":"company"}, "role":role});
            let account = crate::gateway::Account::from_json(&me).unwrap();
            assert!(!sees(Some(&account), false).billing);
            assert!(!sees(Some(&account), false).usage);
            me["permissions"] = serde_json::json!([
                "org.billing",
                "spend.read_all",
                "provider_keys.manage",
                "referrals.read",
                "chat_apps.manage"
            ]);
            let account = crate::gateway::Account::from_json(&me).unwrap();
            let visibility = sees(Some(&account), false);
            assert!(
                visibility.billing
                    && visibility.usage
                    && visibility.providers
                    && visibility.referrals
                    && visibility.slack
            );
            assert_eq!(account.role, role);
        }
    }

    #[test]
    fn every_native_settings_page_keeps_a_destination() {
        for id in PageId::ALL.into_iter().filter(|id| !id.is_place()) {
            let section = S::Page(id);
            assert!(
                section.dest().sections().contains(&section)
                    || matches!(id, PageId::ApiExplorer | PageId::Subscriptions),
                "{id:?} lost its destination"
            );
        }
        for section in [
            S::Appearance,
            S::Notifications,
            S::Shortcuts,
            S::ApiKeys,
            S::Account,
            S::Assistant,
        ] {
            assert!(section.dest().sections().contains(&section), "{section:?}");
        }
    }

    #[test]
    fn subsessions_anchors_open_the_same_field_at_launch_and_when_restored() {
        let cx = gpui_kit::TestAppContext::single();
        cx.update(|_| {
            let section = S::Page(PageId::Subsessions);
            for path in [
                "subsessions",
                "session-starts",
                "crew-spend-cap",
                "settings/subsessions#subsessions",
                "/settings#session-starts",
                "/settings/computer#session-starts",
                "/settings/worktrees#crew-spend-cap",
            ] {
                assert_eq!(resolve(path), Some(section), "{path}");
                assert_eq!(resolve_field(path), Some((section, "subsessions")), "{path}");
                assert!(
                    matches!(
                        super::super::last_place::place_of(path, None),
                        Some(super::super::Place::SettingsField(target, "subsessions")) if target == section
                    ),
                    "{path}"
                );
            }
            for term in ["subsession", "orchestration", "delegation", "subagent"] {
                assert!(
                    super::super::settings_search::search(term, &Visibility::all())
                        .iter()
                        .any(|hit| hit.dest == Dest::Computer && hit.section == Some(section)),
                    "{term}"
                );
            }
        });
    }

    #[test]
    fn watch_notice_limit_is_searchable_and_opens_its_row() {
        let section = S::Page(PageId::Subsessions);
        for path in [
            "/settings/computer#watch-notice-limit",
            "/settings/subsessions#watch-notice-limit",
        ] {
            assert_eq!(resolve(path), Some(section));
            assert_eq!(resolve_field(path), Some((section, "watch-notice-limit")));
        }
        for term in ["watch", "wake", "notices"] {
            assert!(
                super::super::settings_search::search(term, &Visibility::all())
                    .iter()
                    .any(|hit| {
                        hit.dest == Dest::Computer
                            && hit.section == Some(section)
                            && hit.anchor == Some("watch-notice-limit")
                    }),
                "{term}"
            );
        }
    }

    /// Subsessions is a section of This computer, after Hooks: no part of the nav holds it alone, and its old
    /// address opens it there.
    #[test]
    fn subsessions_is_a_section_of_this_computer() {
        let section = S::Page(PageId::Subsessions);
        assert_eq!(section.dest(), Dest::Computer);
        assert_eq!(section.anchor(), "subsessions");
        let sections = Dest::Computer.nav_sections(&Visibility::all());
        let hooks = sections.iter().position(|s| *s == S::Page(PageId::Hooks)).unwrap();
        assert_eq!(sections[hooks + 1], section);
        for path in ["/settings/subsessions", "/settings/computer#subsessions"] {
            assert_eq!(resolve(path), Some(section), "{path}");
        }
        let items = nav_items(&Visibility::all(), Dest::Computer);
        assert!(items.contains(&NavItem::Section(section)));
    }

    #[test]
    fn budgets_aliases_target_limits_without_changing_canonical_usage() {
        let usage = S::Page(PageId::Usage);
        assert_eq!(usage.dest(), Dest::Usage);
        assert_eq!(Dest::Usage.target(), None);
        assert_eq!(Dest::Budgets.first(), Some(usage));
        for path in [
            "/budgets",
            "/settings/budgets",
            "/settings/budgets#usage-limit",
            "/budgets#usage-limits",
        ] {
            assert_eq!(resolve(path), Some(usage), "{path}");
            assert_eq!(resolve_field(path), Some((usage, "usage-limits")), "{path}");
        }
        assert_eq!(resolve("/usage"), None);
        assert_eq!(resolve_field("/usage"), None);
    }

    #[test]
    fn old_addresses_open_their_section() {
        for (path, section) in [
            ("/settings", S::Appearance),
            ("/settings/preferences", S::Appearance),
            ("/settings/preferences#shortcuts", S::Shortcuts),
            ("/settings/appearance", S::Appearance),
            ("/settings/notifications", S::Notifications),
            ("/settings/computer", S::Page(PageId::Gateways)),
            ("/settings/privacy", S::Page(PageId::Privacy)),
            ("/settings/privacy#local-session-history", S::Page(PageId::Privacy)),
            ("/settings/privacy#outside-access", S::Page(PageId::Privacy)),
            ("/settings/computer#servers", S::Page(PageId::Servers)),
            ("/settings/computer#branch-prefix", S::Page(PageId::Worktrees)),
            ("/settings/this-computer", S::Page(PageId::DesktopApp)),
            ("/settings/local-sessions", S::Page(PageId::LocalSessions)),
            ("/settings/shared-memory", S::Page(PageId::SharedMemory)),
            ("/settings/computer#shared-memory", S::Page(PageId::SharedMemory)),
            ("/settings/plan-usage", S::Page(PageId::Agents)),
            ("/settings/agents", S::Page(PageId::Agents)),
            ("/settings/subscriptions#agent-codex", S::Page(PageId::Agents)),
            ("/settings/mcp", S::Page(PageId::Mcp)),
            ("/settings/integrations", S::Page(PageId::Connectors)),
            ("/settings/connectors", S::Page(PageId::Connectors)),
            ("/settings/integrations#mcp-servers", S::Page(PageId::Mcp)),
            ("/settings/skills", S::Page(PageId::Skills)),
            ("/skills", S::Page(PageId::Skills)),
            ("/settings/integrations#connectors", S::Page(PageId::Connectors)),
            ("/settings/api-keys", S::ApiKeys),
            ("/keys", S::ApiKeys),
            ("/settings/model-policy#web-search", S::Page(PageId::Policy)),
            ("/members", S::Page(PageId::Members)),
            ("/settings/api-explorer", S::Page(PageId::ApiExplorer)),
            ("/settings/connector-rules", S::Page(PageId::ConnectorRules)),
            ("/settings/connector-rules#who-can-use", S::Page(PageId::ConnectorRules)),
        ] {
            assert_eq!(resolve(path), Some(section), "{path}");
        }
        // Each connectors page links to the other by an address that opens it.
        assert_eq!(
            resolve(crate::pages::connectors_addresses().0),
            Some(S::Page(PageId::Connectors))
        );
        assert_eq!(
            resolve(crate::pages::connectors_addresses().1),
            Some(S::Page(PageId::ConnectorRules))
        );
        assert!(PageId::Skills.is_native());
        assert_eq!(S::Page(PageId::Skills).dest(), Dest::Skills);
        assert_eq!(resolve("/usage"), None);
        assert!(
            Dest::Data
                .fields(&Visibility::all())
                .iter()
                .all(|field| field.section == Some(S::Page(PageId::General)))
        );
        // Account › Assistant's web address is the Assistant's Memory view, not a Settings page: its fields resolve under
        // `/settings/assistant` (`the_assistant_page_and_its_views_open_inside_settings`).
        for dest in Dest::ALL.into_iter().filter(|dest| *dest != Dest::Assistant) {
            for field in dest.fields(&Visibility::all()) {
                if let Some(section) = field.section {
                    assert_eq!(resolve(&format!("{}#{}", dest.web_path(), field.anchor)), Some(section));
                }
            }
        }
    }

    #[test]
    fn data_addresses_open_general_without_changing_its_canonical_destination() {
        let general = S::Page(PageId::General);
        assert_eq!(Dest::Data.first(), Some(general));
        assert_eq!(general.dest(), Dest::General);
        for path in [
            "/settings/data",
            "/settings/data#sharing-settings",
            "/settings/data#retention-days",
        ] {
            assert_eq!(resolve(path), Some(general), "{path}");
        }
        assert_eq!(Dest::Data.row(), Dest::General);
        assert_eq!(Dest::Budgets.sections(), &[S::Page(PageId::Usage)]);
    }

    #[test]
    fn the_nav_layout_rows_and_tabs() {
        let all = Visibility::all();
        let plain = Visibility::default();
        for visibility in [&all, &plain] {
            let parts = layout(visibility);
            assert_eq!(parts[0].0, Part::You);
            assert_eq!(parts[0].1[0], Dest::Account, "Account is first");
            assert_eq!(parts[1].0, Part::Org);
        }
        let parts = layout(&all);
        assert_eq!(
            parts[0].1,
            YOU_ROWS
                .iter()
                .copied()
                .filter(|d| *d == Dest::Account || d.visible(&all))
                .collect::<Vec<_>>()
        );
        assert_eq!(parts[0].1.len(), 11);
        // Keep awake and Schedules are pages inside This computer's fold, its last, not rows of their own.
        assert!(!parts[0].1.contains(&Dest::KeepAwake));
        assert!(!parts[0].1.contains(&Dest::Schedules));
        assert_eq!(Dest::KeepAwake.row(), Dest::Computer);
        assert_eq!(Dest::Schedules.row(), Dest::Computer);
        assert_eq!(
            Dest::Computer.tabs(&all),
            vec![Dest::Computer, Dest::KeepAwake, Dest::Schedules]
        );
        assert_eq!(
            Dest::Computer.nav_sections(&all).last(),
            Some(&S::Page(PageId::Schedules))
        );
        // `settings.open` takes the page's slug, and a schedule's id after `#`.
        assert_eq!(resolve("/settings/schedules"), Some(S::Page(PageId::Schedules)));
        assert_eq!(resolve("/settings/schedules#s_1"), Some(S::Page(PageId::Schedules)));
        let items = nav_items(&all, Dest::KeepAwake);
        assert!(items.contains(&NavItem::Section(S::Page(PageId::KeepAwake))));
        assert_eq!(resolve("/settings/keep-awake"), Some(S::Page(PageId::KeepAwake)));
        assert_eq!(
            resolve("/settings/keep-awake#keep-awake-display"),
            Some(S::Page(PageId::KeepAwake))
        );
        assert_eq!(parts[1].1.first(), Some(&Dest::General));
        assert!(parts[1].1.contains(&Dest::Members) && parts[1].1.contains(&Dest::Policy));
        // Hidden-by-permission rows drop out of the default layout, Account stays.
        let hidden = layout(&plain);
        assert!(hidden[0].1.contains(&Dest::Account));
        assert!(!hidden[0].1.contains(&Dest::Referrals));
        // Tabs live under their rows, never as rows.
        for (_, rows) in &parts {
            assert!(!rows.contains(&Dest::Teams) && !rows.contains(&Dest::Providers));
            assert!(!rows.contains(&Dest::Budgets) && !rows.contains(&Dest::Data) && !rows.contains(&Dest::Design));
        }
        assert_eq!(Dest::Teams.row(), Dest::Members);
        assert_eq!(Dest::Providers.row(), Dest::Policy);
        assert_eq!(Dest::Budgets.row(), Dest::Usage);
        assert_eq!(Dest::Data.row(), Dest::General);
        assert_eq!(Dest::Design.row(), Dest::General);
        assert_eq!(Dest::Skills.row(), Dest::Skills);
        assert_eq!(Dest::Members.tabs(&all), vec![Dest::Members, Dest::Teams]);
        assert_eq!(Dest::Policy.tabs(&all), vec![Dest::Policy, Dest::Providers]);
        assert_eq!(Dest::Usage.tabs(&all), vec![Dest::Usage, Dest::Billing]);
    }

    /// The order and row names the Nexus web app shares (You, then the organization).
    #[test]
    fn rows_follow_the_shared_order_and_names() {
        let titles = |visibility: &Visibility| -> Vec<Vec<&'static str>> {
            layout(visibility)
                .into_iter()
                .map(|(_, rows)| rows.into_iter().map(Dest::row_title).collect())
                .collect()
        };
        assert_eq!(
            titles(&Visibility::all()),
            vec![
                vec![
                    "Account",
                    "Preferences",
                    "This computer",
                    "Nexus",
                    "Agents and plans",
                    "Cloud machines",
                    "Integrations",
                    "Installed",
                    "Developer",
                    "Privacy and devices",
                    "Referrals",
                ],
                vec![
                    "General",
                    "People",
                    "Model access",
                    "Cloud policy",
                    "Integrations and Slack",
                    "Skills",
                    "Repositories",
                    "Usage and billing",
                    "Audit log",
                ],
            ]
        );
        // A hidden row leaves its first visible tab: Billing without Usage, Slack without the connector rules.
        let some = Visibility {
            usage: false,
            connector_rules: false,
            ..Visibility::all()
        };
        let org = &layout(&some)[1].1;
        assert!(org.contains(&Dest::Billing) && org.contains(&Dest::Slack));
        assert!(!org.contains(&Dest::Usage) && !org.contains(&Dest::ConnectorRules));
        // Pages keep their own titles; only the nav row names the group.
        assert_eq!(Dest::ApiKeys.title(), "API keys");
        assert_eq!(Dest::Privacy.nav_sections(&Visibility::all()).len(), 2);
    }

    /// One name for the page that holds the agents' setup: the sidebar row, the page heading, the section's own name
    /// and the setup line's link. A person finds it by the name they read.
    #[test]
    fn the_setup_link_names_the_agents_page() {
        let page = crate::setup::agent::SETTINGS_PAGE;
        assert_eq!(Dest::Subscriptions.row_title(), page, "the sidebar row");
        assert_eq!(Dest::Subscriptions.title(), page, "the page heading");
        assert_eq!(S::Page(PageId::Agents).section_title(), page);
        assert_eq!(PageId::Agents.label(), page);
        assert_eq!(crate::setup::agent::SETTINGS_LINK, format!("{page} ›"));
        assert!(Dest::Subscriptions.sections().contains(&S::Page(PageId::Agents)));
    }

    /// Cloud and Servers left This computer for Cloud machines. Old links open them there.
    #[test]
    fn cloud_and_servers_open_under_cloud_machines() {
        for (path, section) in [
            ("/settings/computer#servers", S::Page(PageId::Servers)),
            ("/settings/computer#cloud", S::Page(PageId::Cloud)),
            ("/settings/servers", S::Page(PageId::Servers)),
            ("/settings/cloud", S::Page(PageId::Cloud)),
            ("/settings/cloud-machines", S::Page(PageId::Cloud)),
        ] {
            assert_eq!(resolve(path), Some(section), "{path}");
            assert_eq!(section.dest(), Dest::CloudMachines, "{path}");
        }
        assert!(!Dest::Computer.sections().contains(&S::Page(PageId::Servers)));
        assert_eq!(Dest::CloudPolicy.web_path(), "settings/cloud-policy");
        assert_eq!(Dest::Installed.web_path(), "settings/installed");
        assert!(Dest::CloudPolicy.first().is_none(), "opens in the browser");
    }

    /// The cloud machines' keep-awake rules are a tab of Cloud machines, after Cloud and Servers. Keep awake keeps only
    /// this computer's, and a search for them opens the tab.
    #[test]
    fn cloud_keep_awake_is_a_tab_of_cloud_machines() {
        let tab = S::Page(PageId::CloudKeepAwake);
        assert_eq!(
            Dest::CloudMachines.sections(),
            [S::Page(PageId::Cloud), S::Page(PageId::Servers), tab]
        );
        assert_eq!(tab.dest(), Dest::CloudMachines);
        assert_eq!(tab.section_title(), "Keep awake");
        assert!(tab.needs_account());
        assert_eq!(Dest::KeepAwake.sections(), [S::Page(PageId::KeepAwake)]);
        assert_eq!(resolve("/settings/cloud-keep-awake"), Some(tab));
        assert_eq!(resolve("/settings/cloud-machines#cloud-keep-awake"), Some(tab));
        let fields = Dest::CloudMachines.fields(&Visibility::all());
        let field = fields.iter().find(|field| field.anchor == "cloud-keep-awake");
        assert_eq!(field.and_then(|field| field.section), Some(tab));
    }

    /// A4: Account › Assistant shows only with an agent API (and in Local mode), under Account. Its row opens its own
    /// page in Settings, and each of the Assistant's views opens inside Settings too. Its web address is the browser's
    /// way in, and never resolves to Settings.
    #[test]
    fn the_assistant_page_and_its_views_open_inside_settings() {
        assert_eq!(Dest::Assistant.group(), Group::Account);
        assert_eq!(Dest::Assistant.sections(), &[S::Assistant]);
        assert_eq!(
            Dest::Assistant.first_for(&Visibility::signed_out(false)),
            Some(S::Assistant)
        );
        assert!(!S::Assistant.needs_account(), "it explains itself without an account");
        assert_eq!(Dest::Assistant.web_path(), "agent?view=memory");
        let anchors: Vec<_> = Dest::Assistant
            .fields(&Visibility::all())
            .into_iter()
            .map(|field| (field.anchor, field.section))
            .collect();
        assert_eq!(
            anchors,
            AssistantPart::ALL.map(|part| (part.anchor(), Some(S::AssistantView(part)))),
            "every view is a field that opens inside Settings"
        );
        for part in AssistantPart::ALL {
            let view = S::AssistantView(part);
            assert_eq!(view.dest(), Dest::Assistant);
            assert!(view.needs_account());
            let path = format!("/settings/assistant#{}", part.anchor());
            assert_eq!(resolve(&path), Some(view), "{path}");
            assert_eq!(resolve_field(&path), None, "a view, not a field to scroll to");
        }
        assert_eq!(resolve("/settings/assistant"), Some(S::Assistant));
        assert_eq!(
            resolve("/agent?view=memory"),
            None,
            "the Memory view's address stays the Assistant's"
        );
        assert_eq!(resolve_local_gateway_link("/settings/assistant"), None);
        let without = sees(None, false);
        assert!(!Dest::Assistant.visible(&without));
        assert!(!layout(&without)[0].1.contains(&Dest::Assistant));
        let with = without.with_assistant(true);
        assert!(Dest::Assistant.visible(&with));
        assert!(layout(&with)[0].1.contains(&Dest::Assistant));
        assert!(
            nav(&with)
                .iter()
                .any(|(group, rows)| *group == Group::Account && rows.contains(&Dest::Assistant))
        );
    }

    /// A22·d: the Assistant's contact card opens Accounts natively, and its Settings where Account › Assistant goes
    /// (`pages/agent/contact_card.rs`).
    #[test]
    fn the_assistant_card_opens_the_homes_settings_has() {
        let accounts = crate::pages::agent::CARD_ACCOUNTS;
        assert!(
            resolve_field(accounts).is_some() || resolve(accounts).is_some(),
            "{accounts}"
        );
        assert_eq!(crate::pages::agent::CARD_SETTINGS, Dest::Assistant.web_path());
    }

    #[test]
    fn design_systems_opens_natively_under_the_existing_general_row() {
        assert_eq!(
            resolve("/settings/design-systems"),
            Some(S::Page(PageId::DesignSystems))
        );
        assert!(PageId::DesignSystems.is_native());
        assert_eq!(S::Page(PageId::DesignSystems).dest(), Dest::Design);
        assert_eq!(Dest::Design.row(), Dest::General);
        assert_eq!(
            Dest::General.nav_sections(&Visibility::all()),
            vec![S::Page(PageId::General), S::Page(PageId::DesignSystems)]
        );
    }

    #[test]
    fn the_open_row_shows_its_sections_as_sub_rows() {
        let all = Visibility::all();
        assert_eq!(
            Dest::Preferences.nav_sections(&all),
            vec![S::Appearance, S::Notifications, S::Shortcuts]
        );
        assert_eq!(
            Dest::Members.nav_sections(&all),
            vec![S::Page(PageId::Members), S::Page(PageId::Teams)]
        );
        assert_eq!(
            Dest::Privacy.nav_sections(&all),
            vec![S::Page(PageId::Privacy), S::Page(PageId::Devices)]
        );
        assert_eq!(Dest::Audit.nav_sections(&all), vec![S::Page(PageId::Audit)]);
        // Only the open row unfolds; a row with one section never does.
        let items = nav_items(&all, Dest::Teams);
        let people = items
            .iter()
            .position(|item| *item == NavItem::Row(Dest::Members))
            .unwrap();
        assert_eq!(items[people + 1], NavItem::Section(S::Page(PageId::Members)));
        assert_eq!(items[people + 2], NavItem::Section(S::Page(PageId::Teams)));
        assert!(!items.contains(&NavItem::Section(S::Appearance)));
        let audit = nav_items(&all, Dest::Audit);
        assert!(audit.iter().all(|item| matches!(item, NavItem::Row(_))));
    }

    #[test]
    fn tables_and_connector_galleries_are_wider_than_a_form() {
        let tables = [
            PageId::Members,
            PageId::Teams,
            PageId::Audit,
            PageId::Repositories,
            PageId::Connectors,
            PageId::ConnectorRules,
        ];
        let all = Visibility::all();
        for dest in Dest::ALL {
            for section in dest.nav_sections(&all) {
                let table = matches!(section, S::Page(id) if tables.contains(&id));
                let want = if table {
                    SettingsWidth::Table
                } else {
                    SettingsWidth::Form
                };
                assert_eq!(section.width(), want, "{section:?} under {dest:?}");
            }
        }
        assert!(SettingsWidth::Table.points() > SettingsWidth::Form.points());
    }

    #[test]
    fn model_access_and_this_computer_keep_one_width() {
        let all = Visibility::all();
        assert_eq!(S::Page(PageId::Mcp).width(), SettingsWidth::Form);
        for row in [Dest::Policy, Dest::Computer, Dest::Preferences] {
            let widths: Vec<_> = row
                .nav_sections(&all)
                .into_iter()
                .map(|section| section.width())
                .collect();
            assert!(
                widths.iter().all(|width| *width == SettingsWidth::Form),
                "{row:?} mixes widths: {widths:?}"
            );
        }
    }
}

#[cfg(test)]
mod local_provider_tests {
    use super::SettingsSection as S;
    use super::*;
    use crate::pages::PageId;

    #[test]
    fn local_provider_route_and_search_are_independent_of_organization_providers() {
        assert_eq!(resolve("/settings/local-providers"), Some(S::LocalProviders));
        assert_eq!(resolve("/settings/providers"), Some(S::Page(PageId::Providers)));
        assert!(!Dest::LocalProviders.visible(&Visibility::default()));

        let local = Visibility::signed_out(false);
        assert!(Dest::LocalProviders.visible(&local));
        assert!(Dest::Providers.visible(&local));
        for query in ["BYOK", "bring your own key", "model server"] {
            let hits = crate::workspace::settings_search::search(query, &local);
            assert!(hits.iter().any(|hit| hit.section == Some(S::LocalProviders)), "{query}");
        }

        let member = Visibility {
            local_providers: true,
            ..Visibility::default()
        };
        assert!(Dest::LocalProviders.visible(&member));
        assert!(!Dest::Providers.visible(&member));
        assert!(Dest::Providers.visible(&Visibility::all()));
    }

    #[test]
    fn keyboard_nav_keeps_local_providers_after_computer_in_you() {
        let signed_in = Visibility {
            local_providers: true,
            ..Visibility::all()
        };
        let parts = layout(&signed_in);
        assert_eq!(parts[0].0, Part::You);
        assert!(parts[0].1.contains(&Dest::Integrations), "personal Connections");
        assert_eq!(parts[1].0, Part::Org);
        assert!(parts[1].1.contains(&Dest::ConnectorRules), "organization Integrations");
        assert!(!parts[1].1.contains(&Dest::LocalProviders));

        // Local providers is a section of This computer, right after its own sections.
        assert!(!parts[0].1.contains(&Dest::LocalProviders));
        assert_eq!(Dest::LocalProviders.row(), Dest::Computer);
        let rows = nav_items(&signed_in, Dest::LocalProviders);
        assert!(rows.contains(&NavItem::Section(S::LocalProviders)));
    }
}
