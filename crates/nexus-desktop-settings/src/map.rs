//! Settings' map: the Nexus app's registry (`ui/src/components/nexus-ui/settings-navigation.ts`, `settingsNav`), in
//! Rust. Navigation, search, history and old links read it. Each destination and field has the Nexus app's stable ID:
//! its slug (`computer`) and its anchor (`branch-prefix`). A test reads the TypeScript file and fails when the two
//! maps differ, so a change there needs one here.
//!
//! Global holds Preferences and Computer, for every account. The current account's groups follow: Account, People,
//! Controls, Tools, Activity and Admin. A destination this build does not draw opens in the browser, by name.
//!
//! A destination is drawn from [`SettingsSection`]s. Preferences, Computer, Subscriptions and Integrations stack
//! several native views on one page, with a section index. Old sections (Appearance, Gateways, MCP servers…) stay valid
//! places: each opens its destination at its own section.

use nexus_desktop_ui::settings_fields::AccountField;
use nexus_desktop_values::page_id::PageId;

use crate::assistant::Part as AssistantPart;

/// The name of the agents' page.
pub const AGENTS_PAGE: &str = "Agents and plans";
/// Fields that need an account. The views that draw them read their anchors here.
pub const CLAUDE_ROUTING: AccountField = AccountField("agent-claude");
pub const CODEX_ROUTING: AccountField = AccountField("agent-codex");
pub const SHOW_ONLINE: AccountField = AccountField("show-online");
/// "Mark a found setting".
pub const FOUND_SETTING: &str = "found-setting";

/// A group of the nav (`SettingsGroupId`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Global,
    Account,
    People,
    Controls,
    Tools,
    Activity,
    Admin,
}

impl Group {
    pub const ALL: [Group; 7] = [
        Group::Global,
        Group::Account,
        Group::People,
        Group::Controls,
        Group::Tools,
        Group::Activity,
        Group::Admin,
    ];

    /// The small label over the rows; Global has none.
    pub fn label(self) -> &'static str {
        match self {
            Group::Global => "",
            Group::Account => "Account",
            Group::People => "People",
            Group::Controls => "Controls",
            Group::Tools => "Tools",
            Group::Activity => "Activity",
            Group::Admin => "Admin",
        }
    }
}

/// A destination of Settings: one row of the nav.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dest {
    Preferences,
    Computer,
    /// Where your sessions run off this computer: your own Linux servers and Nexus cloud. Stored per person, so it
    /// is not part of This computer.
    CloudMachines,
    KeepAwake,
    /// This build's own: every scheduled session, on this computer, its servers and cloud machines, under This
    /// computer. The Nexus app keeps them on its Projects page, so the parity tests leave this row out.
    Schedules,
    LocalProviders,
    Privacy,
    Subscriptions,
    ApiKeys,
    Developer,
    Devices,
    Referrals,
    Members,
    Teams,
    Budgets,
    Policy,
    Providers,
    Slack,
    /// The person's own connector accounts and this computer's MCP servers. This build titles it Connections.
    Integrations,
    /// This build's own: the organization's connector rules, for owners and admins. Nexus UI keeps them on
    /// its one connectors page, so the parity tests leave this row out.
    ConnectorRules,
    Skills,
    Repositories,
    Usage,
    Audit,
    General,
    Design,
    Billing,
    Data,
    /// The organization's cloud rules: where cloud machines run, when they sleep and where they connect. Nexus UI
    /// draws the page; this build opens it in the browser.
    CloudPolicy,
    /// What you added from the catalog. Nexus UI draws the page; this build opens it in the browser.
    Installed,
    /// This build's own: who is signed in, and Sign out. Opened from the account's name, not a row.
    Account,
    /// Account › Assistant (brand v5 A4): the Assistant's settings, shown with an agent API and in Local mode. Its page
    /// lists the Assistant's views, and each opens inside Settings (`settings_assistant.rs`). Its web address is the
    /// browser's way in only where the Assistant is not here.
    Assistant,
}

/// A section of Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSection {
    Appearance,
    Notifications,
    ApiKeys,
    Shortcuts,
    Account,
    LocalProviders,
    GatewayLink(Dest),
    /// A page drawn by `pages/`.
    Page(PageId),
    /// Account › Assistant's page: what the Assistant knows and does, and the pause (`settings_assistant.rs`).
    Assistant,
    /// One of the Assistant's views, inside Settings under "Nexus › <view>".
    AssistantView(AssistantPart),
}

impl SettingsSection {
    pub fn label(self) -> &'static str {
        match self {
            SettingsSection::Appearance => "Appearance",
            SettingsSection::Notifications => "Notifications",
            SettingsSection::ApiKeys => "API keys",
            SettingsSection::Shortcuts => "Keyboard shortcuts",
            SettingsSection::Account => "Account",
            SettingsSection::LocalProviders => "Local providers",
            SettingsSection::GatewayLink(dest) => dest.title(),
            SettingsSection::Page(id) => id.label(),
            SettingsSection::Assistant => "Nexus",
            SettingsSection::AssistantView(part) => part.title(),
        }
    }

    /// Whether it shows an account's own data. The others work with no sign-in.
    pub fn needs_account(self) -> bool {
        match self {
            Self::Page(id) => !matches!(
                id,
                PageId::Subscriptions
                    | PageId::Agents
                    | PageId::Mcp
                    | PageId::Browse
                    | PageId::Gateways
                    | PageId::Worktrees
                    | PageId::Subsessions
                    | PageId::Hooks
                    | PageId::Servers
                    | PageId::DesktopApp
                    | PageId::KeepAwake
                    | PageId::Schedules
                    | PageId::LocalSessions
                    | PageId::SharedMemory
                    | PageId::Privacy
            ),
            Self::Account | Self::ApiKeys | Self::GatewayLink(_) | Self::AssistantView(_) => true,
            // Without an account, the Assistant's page says why it is not here (`settings_assistant.rs`).
            Self::Appearance | Self::Notifications | Self::Shortcuts | Self::LocalProviders | Self::Assistant => false,
        }
    }
}

/// What decides which rows show (`SettingsNavOptions`). This build is the desktop app, and draws Members and
/// Repositories itself, so `desktop` and `serverPages` are always on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Visibility {
    pub managed_gateway: bool,
    pub local_providers: bool,
    pub signed_out: bool,
    pub billing: bool,
    pub usage: bool,
    pub referrals: bool,
    pub providers: bool,
    pub slack: bool,
    pub personal: bool,
    /// The app has an agent API, so the Assistant shows (`nexus_desktop_core::agent::configured`).
    pub assistant: bool,
    /// Account › Developer apps: Gateway has `/v1/developer/clients` (`NEXUS_OAUTH_CLIENT_TIERS=on`).
    pub developer: bool,
    /// An owner or admin (`policy.manage`): the organization's connector rules show.
    pub connector_rules: bool,
}

impl Visibility {
    /// From `GET /v1/tenants/me`'s permissions, as `settings-search.tsx` reads them. No account: none of them.
    pub fn of(permissions: &[String], personal: bool, managed_gateway: bool) -> Visibility {
        let can = |permission: &str| permissions.iter().any(|p| p == permission);
        Visibility {
            managed_gateway,
            local_providers: false,
            signed_out: false,
            billing: can("org.billing"),
            usage: can("spend.read_all"),
            referrals: can("referrals.read"),
            providers: can("provider_keys.manage"),
            slack: can("chat_apps.manage"),
            personal,
            assistant: false,
            developer: false,
            connector_rules: can("policy.manage"),
        }
    }

    pub fn signed_out(managed_gateway: bool) -> Visibility {
        Visibility {
            managed_gateway,
            local_providers: true,
            signed_out: true,
            ..Visibility::all()
        }
    }

    /// With the Assistant's row, when the app has an agent API.
    pub fn with_assistant(self, assistant: bool) -> Visibility {
        Visibility { assistant, ..self }
    }

    /// Every shared row, for address resolution and the Nexus app's test fixtures.
    pub fn all() -> Visibility {
        Visibility {
            managed_gateway: false,
            local_providers: false,
            signed_out: false,
            billing: true,
            usage: true,
            referrals: true,
            providers: true,
            slack: true,
            personal: false,
            assistant: true,
            developer: true,
            connector_rules: true,
        }
    }
}

/// A setting on a destination (`SettingsField`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Field {
    pub account: Option<AccountField>,
    pub label: &'static str,
    pub description: &'static str,
    pub anchor: &'static str,
    pub keywords: &'static [&'static str],
    /// The section here that draws it; None for a browser destination.
    pub section: Option<SettingsSection>,
}

const fn field(
    label: &'static str,
    description: &'static str,
    anchor: &'static str,
    keywords: &'static [&'static str],
    section: SettingsSection,
) -> Field {
    Field {
        account: None,
        label,
        description,
        anchor,
        keywords,
        section: Some(section),
    }
}

const fn account_field(
    label: &'static str,
    description: &'static str,
    control: AccountField,
    keywords: &'static [&'static str],
    section: SettingsSection,
) -> Field {
    Field {
        account: Some(control),
        ..field(label, description, control.0, keywords, section)
    }
}

use SettingsSection as S;

const PREFERENCES_SECTIONS: &[SettingsSection] = &[S::Appearance, S::Notifications, S::Shortcuts];
const COMPUTER_SECTIONS: &[SettingsSection] = &[
    S::Page(PageId::Gateways),
    S::Page(PageId::Worktrees),
    S::Page(PageId::Hooks),
    S::Page(PageId::Subsessions),
    S::Page(PageId::DesktopApp),
    S::Page(PageId::LocalSessions),
    S::Page(PageId::SharedMemory),
];
/// Keep awake here is the cloud machines' own rules; this computer's stay under Keep awake.
const CLOUD_MACHINES_SECTIONS: &[SettingsSection] = &[
    S::Page(PageId::Cloud),
    S::Page(PageId::Servers),
    S::Page(PageId::CloudKeepAwake),
];
const SUBSCRIPTIONS_SECTIONS: &[SettingsSection] = &[S::Page(PageId::Agents)];
const INTEGRATIONS_SECTIONS: &[SettingsSection] = &[S::Page(PageId::Connectors), S::Page(PageId::Mcp)];
/// Skills, and the instructions every cloud agent session gets: what Nexus gives an agent besides tools. Bring your
/// setup imports both, and MCP servers, from Claude Code, Cursor and Codex.
const SKILLS_SECTIONS: &[SettingsSection] = &[
    S::Page(PageId::Skills),
    S::Page(PageId::Browse),
    S::Page(PageId::Instructions),
    S::Page(PageId::ImportSetup),
];

impl Dest {
    /// Every destination, in the nav's order.
    pub const ALL: [Dest; 32] = [
        Dest::Preferences,
        Dest::Computer,
        Dest::CloudMachines,
        Dest::KeepAwake,
        Dest::Schedules,
        Dest::LocalProviders,
        Dest::Privacy,
        Dest::Subscriptions,
        Dest::ApiKeys,
        Dest::Developer,
        Dest::Devices,
        Dest::Referrals,
        Dest::Members,
        Dest::Teams,
        Dest::Budgets,
        Dest::Policy,
        Dest::Providers,
        Dest::Slack,
        Dest::Integrations,
        Dest::ConnectorRules,
        Dest::Skills,
        Dest::Repositories,
        Dest::Usage,
        Dest::Audit,
        Dest::General,
        Dest::Design,
        Dest::Billing,
        Dest::Data,
        Dest::CloudPolicy,
        Dest::Installed,
        Dest::Account,
        Dest::Assistant,
    ];

    /// The stable ID: the Nexus app's page slug under `/settings/`.
    pub fn slug(self) -> &'static str {
        match self {
            Dest::Preferences => "preferences",
            Dest::Computer => "computer",
            Dest::CloudMachines => "cloud-machines",
            Dest::CloudPolicy => "cloud-policy",
            Dest::Installed => "installed",
            Dest::KeepAwake => "keep-awake",
            Dest::Schedules => "schedules",
            Dest::Privacy => "privacy",
            Dest::Subscriptions => "subscriptions",
            Dest::ApiKeys => "api-keys",
            Dest::Developer => "developer",
            Dest::Devices => "devices",
            Dest::Referrals => "referrals",
            Dest::Members => "members",
            Dest::Teams => "teams",
            Dest::Budgets => "budgets",
            Dest::Policy => "model-policy",
            Dest::Providers => "providers",
            Dest::LocalProviders => "local-providers",
            Dest::Slack => "slack",
            Dest::Integrations => "integrations",
            Dest::ConnectorRules => "connector-rules",
            Dest::Skills => "skills",
            Dest::Repositories => "repositories",
            Dest::Usage => "usage",
            Dest::Audit => "audit",
            Dest::General => "general",
            Dest::Design => "design-systems",
            Dest::Billing => "billing",
            Dest::Data => "data",
            Dest::Account => "account",
            Dest::Assistant => "assistant",
        }
    }

    /// Nexus UI's path under `/app/<org>/`, for a browser handoff.
    pub fn web_path(self) -> String {
        match self {
            Dest::Referrals => "referrals".into(),
            Dest::Skills => "skills".into(),
            Dest::Usage => "usage".into(),
            Dest::Assistant => "agent?view=memory".into(),
            // Its page under Integrations. The old `settings/slack` redirects there.
            Dest::Slack => "settings/connectors/slack".into(),
            other => format!("settings/{}", other.slug()),
        }
    }

    /// The row's one-word label.
    pub fn label(self) -> &'static str {
        match self {
            Dest::Preferences => "Preferences",
            Dest::Computer => "Computer",
            Dest::CloudMachines => "Cloud machines",
            Dest::CloudPolicy => "Cloud policy",
            Dest::Installed => "Installed",
            Dest::KeepAwake => "Keep awake",
            Dest::Schedules => "Schedules",
            Dest::Privacy => "Privacy",
            Dest::Subscriptions => "Subscriptions",
            Dest::ApiKeys => "Keys",
            Dest::Developer => "Developer apps",
            Dest::Devices => "Devices",
            Dest::Referrals => "Referrals",
            Dest::Members => "Members",
            Dest::Teams => "Teams",
            Dest::Budgets => "Budgets",
            Dest::Policy => "Policy",
            Dest::Providers => "Providers",
            Dest::LocalProviders => "Local providers",
            Dest::Slack => "Slack",
            Dest::Integrations => "Integrations",
            Dest::ConnectorRules => "Integrations",
            Dest::Skills => "Skills",
            Dest::Repositories => "Repositories",
            Dest::Usage => "Usage",
            Dest::Audit => "Audit",
            Dest::General => "General",
            Dest::Design => "Design",
            Dest::Billing => "Billing",
            Dest::Data => "Data",
            Dest::Account => "Account",
            Dest::Assistant => "Nexus",
        }
    }

    pub fn group(self) -> Group {
        match self {
            Dest::Preferences
            | Dest::Computer
            | Dest::KeepAwake
            | Dest::Schedules
            | Dest::Privacy
            | Dest::LocalProviders => Group::Global,
            Dest::Assistant
            | Dest::Subscriptions
            | Dest::ApiKeys
            | Dest::Developer
            | Dest::Devices
            | Dest::Referrals
            | Dest::CloudMachines
            | Dest::Installed
            | Dest::Account => Group::Account,
            Dest::Members | Dest::Teams => Group::People,
            Dest::Budgets | Dest::Policy | Dest::Providers => Group::Controls,
            // Slack is a connector: the Nexus app shows it on Integrations, under Tools.
            Dest::Integrations | Dest::ConnectorRules | Dest::Skills | Dest::Repositories | Dest::Slack => Group::Tools,
            Dest::Usage | Dest::Audit => Group::Activity,
            Dest::General | Dest::Design | Dest::Billing | Dest::Data | Dest::CloudPolicy => Group::Admin,
        }
    }

    pub fn description(self, visibility: &Visibility) -> &'static str {
        match self {
            Dest::Preferences => "How Nexus looks, alerts you and answers your keys on this device.",
            Dest::Computer => "Gateways, worktrees, subsessions, the app and its history, on this computer only.",
            Dest::CloudMachines => "Where your sessions run when this computer is off: Nexus cloud and your servers.",
            Dest::CloudPolicy => {
                "Where your organization's cloud machines run, when they sleep and where they connect."
            }
            Dest::Installed => "Bots, setups and themes you added from the catalog. Update or remove them.",
            Dest::KeepAwake => "Which agent work keeps this computer awake, and for how long.",
            Dest::Schedules => "Every scheduled session, who added it, and when it runs next. Turn any one off here.",
            Dest::Privacy => "Local conversation discovery, outside access and account privacy controls.",
            Dest::Subscriptions => {
                "Choose how each coding agent pays, and manage the Claude and ChatGPT accounts on this computer."
            }
            Dest::ApiKeys => "API keys that authenticate your tools and scripts against Gateway.",
            Dest::Developer => "Register a fork of a Nexus app and get its client ID.",
            Dest::Devices => "The devices that can read your synced sessions, and pairing a new one.",
            Dest::Referrals => "Earn credit for your Personal account and track referral rewards.",
            Dest::Members => "People and their roles.",
            Dest::Teams => "Team membership and organization units.",
            Dest::Budgets => {
                "Organization budget, default and individual person limits, card usage limit and team caps. Setting a cap does not buy credits."
            }
            Dest::Policy if visibility.personal => "Which models and tools you can use.",
            Dest::Policy => "Which models and tools teams can use.",
            Dest::Providers => "Provider API keys and organization model access.",
            Dest::LocalProviders => "Manage API keys and model servers saved on this computer.",
            Dest::Slack => "Slack workspaces bound to this organization.",
            Dest::Integrations => "Your own accounts on other services, and the MCP servers on this computer.",
            Dest::ConnectorRules => {
                "Who in your organization can use each connector, its shared account, and what agents may change."
            }
            Dest::Skills => "Your skills, and the ones your organization shares.",
            Dest::Repositories => "Repositories connected through the Nexus GitHub App.",
            Dest::Usage => "Activity and model costs. Spending limits are set in Budgets.",
            Dest::Audit => "Review changes to settings and access.",
            Dest::General if visibility.personal => "Your account's name, logo and address.",
            Dest::General => "Your organization's name, logo and address.",
            Dest::Design => "The tokens and notes Nexus Design makes and checks designs with.",
            Dest::Billing => "Buy credits, check credit balances, and manage payments and receipts.",
            Dest::Data => "How long chats are kept, and who can open what you share.",
            Dest::Account => "Who you are signed in as, and signing out.",
            Dest::Assistant => "Your Nexus: what it knows and what it does without asking.",
        }
    }

    pub fn keywords(self) -> &'static [&'static str] {
        match self {
            Dest::Preferences => &["appearance", "accessibility", "shortcuts", "notifications"],
            Dest::Computer => &["this computer", "this mac", "machine", "desktop app"],
            Dest::CloudMachines => &["cloud", "servers", "cloud machine"],
            Dest::CloudPolicy => &["cloud", "idle", "egress", "placement", "own cloud", "cloud machine"],
            Dest::Installed => &["catalog", "plugins", "installed", "update", "remove", "uninstall"],
            Dest::KeepAwake => &["sleep", "awake", "display", "screen", "idle", "wake-up"],
            Dest::Schedules => &[
                "schedule",
                "cron",
                "recurring",
                "every",
                "webhook",
                "scheduled sessions",
            ],
            Dest::Privacy => &["private", "isolation", "separate", "permissions"],
            Dest::Subscriptions => &[
                "plan usage",
                "subscription",
                "quota",
                "limits",
                "routing",
                "coding agents",
            ],
            Dest::ApiKeys => &["api keys", "token", "credentials", "authentication", "secret"],
            Dest::Developer => &[
                "oauth",
                "client id",
                "client_id",
                "fork",
                "app",
                "developer",
                "register",
                "scopes",
                "revoke",
            ],
            Dest::Devices => &[
                "encryption",
                "end-to-end",
                "pairing",
                "trusted",
                "qr code",
                "revoke",
                "browser",
                "fingerprint",
            ],
            Dest::Referrals => &["invite", "friend"],
            Dest::Members => &["users", "invite", "permissions", "access"],
            Dest::Teams => &["groups", "departments", "members"],
            Dest::Budgets => &["limit", "cap", "spending", "default", "person"],
            Dest::Policy => &[
                "model policy",
                "rules",
                "allowlist",
                "blocklist",
                "permissions",
                "access",
                "allowed",
                "denied",
            ],
            Dest::LocalProviders => &[
                "api key",
                "byok",
                "bring your own key",
                "anthropic",
                "openai",
                "model server",
            ],
            Dest::Providers => &["byok", "bring your own key", "anthropic", "openai", "credentials"],
            Dest::Slack => &["chat", "workspace", "install", "app"],
            Dest::Integrations => &["mcp", "model context protocol", "connectors", "connections", "tools"],
            Dest::ConnectorRules => &[
                "connectors",
                "who can use",
                "availability",
                "organization account",
                "agent writes",
                "write grants",
            ],
            Dest::Skills => &["skill md", "library", "slash", "promotions"],
            Dest::Repositories => &["repo", "github", "gitlab", "indexing"],
            Dest::Usage => &["costs", "calls", "reports", "consumption"],
            Dest::Audit => &["audit log", "history", "activity", "events"],
            Dest::General => &["organization", "workspace", "company"],
            Dest::Design => &[
                "design",
                "tokens",
                "brand",
                "css variables",
                "tailwind",
                "default",
                "nexus design",
            ],
            Dest::Billing => &["invoice", "payment", "credits", "buy", "top up", "referral rewards"],
            Dest::Data => &["retention", "sharing", "privacy"],
            // This build's words for its own page.
            Dest::Account => &["profile", "sign out", "email"],
            Dest::Assistant => &["agent", "nexus", "memory", "approvals", "your agent"],
        }
    }

    /// Old addresses that open this destination (`also`), beside `/settings/<slug>`.
    pub fn also(self) -> &'static [&'static str] {
        match self {
            Dest::Preferences => &["/settings"],
            Dest::Computer => &[
                "/settings/this-computer",
                "/settings/gateways",
                "/settings/worktrees",
                "/settings/local-sessions",
            ],
            Dest::CloudMachines => &["/settings/servers", "/settings/cloud"],
            Dest::Subscriptions => &["/settings/plan-usage", "/settings/agents"],
            Dest::ApiKeys => &["/keys"],
            Dest::Members => &["/members"],
            Dest::Teams => &["/teams"],
            Dest::Budgets => &["/budgets"],
            Dest::Providers => &["/settings/provider-keys"],
            Dest::Integrations => &["/settings/mcp", "/settings/connectors"],
            Dest::Repositories => &["/repositories", "/settings/github"],
            Dest::Audit => &["/audit"],
            Dest::Billing => &["/billing"],
            _ => &[],
        }
    }

    /// Whether this account sees the row (`settingsNav`'s filters). Account is never a row.
    pub fn visible(self, visibility: &Visibility) -> bool {
        match self {
            Dest::LocalProviders => visibility.local_providers,
            Dest::Referrals => visibility.referrals,
            Dest::Developer => visibility.developer,
            Dest::Members | Dest::Teams => !visibility.personal,
            Dest::Providers => visibility.providers,
            Dest::Slack => visibility.slack,
            Dest::Billing => visibility.billing,
            Dest::Usage => visibility.usage,
            Dest::Account => false,
            Dest::Assistant => visibility.assistant,
            Dest::ConnectorRules => visibility.connector_rules,
            Dest::CloudPolicy | Dest::Installed => !visibility.signed_out,
            _ => true,
        }
    }

    /// The sections drawn on its page, top to bottom. Empty: this build does not draw it, and it opens in the browser.
    pub fn sections(self) -> &'static [SettingsSection] {
        match self {
            Dest::Preferences => PREFERENCES_SECTIONS,
            Dest::Computer => COMPUTER_SECTIONS,
            Dest::CloudMachines => CLOUD_MACHINES_SECTIONS,
            Dest::KeepAwake => &[S::Page(PageId::KeepAwake)],
            Dest::Schedules => &[S::Page(PageId::Schedules)],
            Dest::Privacy => &[S::Page(PageId::Privacy)],
            Dest::Subscriptions => SUBSCRIPTIONS_SECTIONS,
            Dest::Integrations => INTEGRATIONS_SECTIONS,
            Dest::ConnectorRules => &[S::Page(PageId::ConnectorRules)],
            Dest::ApiKeys => &[S::ApiKeys],
            Dest::Account => &[S::Account],
            Dest::Devices => &[S::Page(PageId::Devices)],
            Dest::Referrals => &[S::Page(PageId::Referrals)],
            Dest::Members => &[S::Page(PageId::Members)],
            Dest::Teams => &[S::Page(PageId::Teams)],
            Dest::Policy => &[S::Page(PageId::Policy)],
            Dest::Providers => &[S::Page(PageId::Providers)],
            Dest::LocalProviders => &[S::LocalProviders],
            Dest::Repositories => &[S::Page(PageId::Repositories)],
            Dest::Audit => &[S::Page(PageId::Audit)],
            Dest::General | Dest::Data => &[S::Page(PageId::General)],
            Dest::Design => &[S::Page(PageId::DesignSystems)],
            Dest::Billing => &[S::Page(PageId::Billing)],
            Dest::Usage | Dest::Budgets => &[S::Page(PageId::Usage)],
            Dest::Skills => SKILLS_SECTIONS,
            Dest::Assistant => &[S::Assistant],
            Dest::Developer | Dest::Slack | Dest::CloudPolicy | Dest::Installed => &[],
        }
    }

    /// The section a nav row opens: the page's first.
    pub fn target(self) -> Option<&'static str> {
        (self == Dest::Budgets).then_some("usage-limits")
    }

    pub fn first(self) -> Option<SettingsSection> {
        self.sections().first().copied()
    }

    pub fn first_for(self, visibility: &Visibility) -> Option<SettingsSection> {
        if visibility.signed_out {
            self.sections()
                .iter()
                .copied()
                .find(|section| !section.needs_account())
                .or_else(|| self.first())
        } else {
            self.first()
        }
    }

    /// Its settings, for search (`fields`). Visibility removes the ones this account cannot use.
    pub fn fields(self, visibility: &Visibility) -> Vec<Field> {
        let gateways = S::Page(PageId::Gateways);
        let worktrees = S::Page(PageId::Worktrees);
        let app = S::Page(PageId::DesktopApp);
        match self {
            Dest::KeepAwake => {
                let page = S::Page(PageId::KeepAwake);
                vec![
                    field(
                        "Keep this computer awake while agents work",
                        "Agents' work holds off idle sleep.",
                        "keep-awake",
                        &["sleep", "caffeinate"],
                        page,
                    ),
                    field(
                        "Keep the display on",
                        "Off: the screen may dim and lock, and the computer stays awake.",
                        "keep-awake-display",
                        &["screen", "dim", "lock"],
                        page,
                    ),
                    field(
                        "Activity scope",
                        "Which activities hold the computer awake: turns, background commands, wake-ups, sub-agents, subsessions and other machines.",
                        "keep-awake-scope",
                        &["wake-up", "background command", "sub-agent"],
                        page,
                    ),
                ]
            }
            Dest::Preferences => {
                let mut fields = vec![
                    field(
                        "Theme",
                        "Follow your system, or choose light or dark mode.",
                        "theme",
                        &["appearance", "color", "colour"],
                        S::Appearance,
                    ),
                    field(
                        "Language",
                        "Show the app in English, Spanish or Portuguese, or follow your computer.",
                        "language",
                        &[
                            "idioma",
                            "locale",
                            "translation",
                            "español",
                            "português",
                            "spanish",
                            "portuguese",
                        ],
                        S::Appearance,
                    ),
                    field(
                        "Transparency",
                        "Let your desktop show through the window: opaque, frost or glass, or fine-tune it.",
                        "transparency",
                        &[
                            "frost",
                            "glass",
                            "opaque",
                            "blur",
                            "fine-tune",
                            "slider",
                            "custom",
                            "translucent",
                            "see-through",
                            "vibrancy",
                        ],
                        S::Appearance,
                    ),
                    field(
                        "Text size",
                        "Scale text in the app, code, and terminal.",
                        "text-size",
                        &["font", "zoom", "larger", "smaller", "scale"],
                        S::Appearance,
                    ),
                    field(
                        "Reduce motion",
                        "Reduce animated effects in the app.",
                        "reduce-motion",
                        &["animations", "movement", "accessibility"],
                        S::Appearance,
                    ),
                    field(
                        "Mark a found setting",
                        "How a setting you pick in Search settings shows where it is, after the page moves to it.",
                        FOUND_SETTING,
                        &[
                            "highlight",
                            "focus",
                            "flash",
                            "animation",
                            "search result",
                            "found",
                            "jump",
                            "trace",
                        ],
                        S::Appearance,
                    ),
                    field(
                        "Agent logos",
                        "Show which agent runs each session, as Claude's or Codex's mark.",
                        "agent-logos",
                        &["icon", "claude", "codex", "provider", "harness", "badge"],
                        S::Appearance,
                    ),
                    field(
                        "Minimal composer",
                        "One line to type in, with the project, model and usage under it. Off: the classic box with its toolbar.",
                        "minimal-composer",
                        &["composer", "classic", "toolbar", "prompt box", "input", "compact"],
                        S::Appearance,
                    ),
                    field(
                        "Pin the prompt while scrolling",
                        "Scrolled up in a session, the message being answered stays at the top. Click it to go back to it.",
                        "pin-prompt",
                        &["pinned", "sticky", "floating", "last message", "scroll", "transcript"],
                        S::Appearance,
                    ),
                    field(
                        "Notifications",
                        "Get an alert when a session needs your attention.",
                        "notifications",
                        &["alerts", "sound", "banner", "finished", "completion"],
                        S::Notifications,
                    ),
                    field(
                        "Keyboard shortcuts",
                        "Find keyboard commands for moving around Nexus.",
                        "shortcuts",
                        &["hotkeys", "keybindings", "keys"],
                        S::Shortcuts,
                    ),
                ];
                fields.push(field(
                    "New design",
                    "Show a column of tabs beside the selected list in the sidebar.",
                    "new-design",
                    &["sidebar", "rail", "tabs", "layout", "redesign", "beta"],
                    S::Appearance,
                ));
                fields.push(field(
                    "Section in New session",
                    "Pick the section a new session goes in, beside its project.",
                    "new-session-section",
                    &["section", "group", "folder", "new session", "composer", "picker"],
                    S::Appearance,
                ));
                if !visibility.personal {
                    fields.push(field(
                        "Show team in sidebar",
                        "Show who on your team is online above your name in the sidebar.",
                        "show-team",
                        &["team", "presence", "teammates", "online", "sidebar", "members"],
                        S::Appearance,
                    ));
                    fields.push(account_field(
                        "Show when I'm online",
                        "Let teammates see when you have Nexus open, and what you are doing.",
                        SHOW_ONLINE,
                        &[
                            "presence",
                            "online",
                            "status",
                            "team",
                            "privacy",
                            "green dot",
                            "activity",
                        ],
                        S::Appearance,
                    ));
                }
                fields
            }
            Dest::CloudMachines => vec![
                field(
                    "Servers",
                    "Run coding sessions on your own Linux machines.",
                    "servers",
                    &["ssh", "host", "remote"],
                    S::Page(PageId::Servers),
                ),
                field(
                    "Cloud",
                    "Run sessions on a cloud machine that keeps going when your laptop sleeps.",
                    "cloud",
                    &["cloud machine", "sandbox", "remote", "sleep", "github"],
                    S::Page(PageId::Cloud),
                ),
                field(
                    "Keep cloud machines awake",
                    "When your cloud machines sleep, which work keeps them awake, and for how long.",
                    "cloud-keep-awake",
                    &[
                        "keep awake",
                        "sleep after",
                        "idle",
                        "background commands",
                        "longest hold",
                        "let it sleep",
                    ],
                    S::Page(PageId::CloudKeepAwake),
                ),
            ],
            Dest::Computer => {
                let mut fields = vec![
                    field(
                        "Gateways",
                        if visibility.managed_gateway {
                            "The gateway address set by your organization."
                        } else {
                            "Add or switch the gateway Nexus connects to."
                        },
                        "gateways",
                        &["connection", "endpoint", "environment", "server url"],
                        gateways,
                    ),
                    field(
                        "Gateway address",
                        "The endpoint for your current gateway.",
                        "gateway-address",
                        &["base url", "server address", "connection"],
                        gateways,
                    ),
                ];
                if !visibility.managed_gateway {
                    fields.push(field(
                        "Add a Gateway",
                        "Connect to another gateway address.",
                        "add-gateway",
                        &["endpoint", "connection"],
                        gateways,
                    ));
                }
                fields.extend([
                    field(
                        "Worktree location",
                        "Where new session checkouts are stored.",
                        "worktrees",
                        &["folder", "directory", "path", "worktree", "git", "checkouts"],
                        worktrees,
                    ),
                    field(
                        "Worktree cleanup",
                        "Remove session checkouts by rule, when nothing would be lost.",
                        "worktree-cleanup",
                        &["delete", "disk", "merged", "archived", "idle", "worktree"],
                        worktrees,
                    ),
                    field(
                        "Branch names",
                        "What new worktree branches start with.",
                        "branch-prefix",
                        &["prefix", "branch", "naming", "git"],
                        worktrees,
                    ),
                    field(
                        "Hooks",
                        "Run a command when a coding session finishes, needs you, merges or fails a check.",
                        "hooks",
                        &["hook", "script", "command", "automation", "event", "shell"],
                        S::Page(PageId::Hooks),
                    ),
                    field(
                        "Subsessions",
                        "Let agents start their own sessions, and set limits on them.",
                        "subsessions",
                        &["subsession", "orchestration", "delegation", "subagent", "limits"],
                        S::Page(PageId::Subsessions),
                    ),
                    field(
                        "Wake-ups from finished commands",
                        "Unlimited by default. Set a number to limit how many watched commands can wake a session before you send a message.",
                        "watch-notice-limit",
                        &["watch", "wake", "notices"],
                        S::Page(PageId::Subsessions),
                    ),
                    field(
                        "Project setup scripts",
                        "Commands to run before a coding session starts.",
                        "setup-scripts",
                        &["install", "initialization", "setup"],
                        worktrees,
                    ),
                    field(
                        "Global shortcut",
                        "Open Nexus from any app.",
                        "global-shortcut",
                        &["hotkey", "option space", "keyboard"],
                        app,
                    ),
                    field(
                        "Screen recording shortcut",
                        "Record your screen and voice for an agent.",
                        "record-shortcut",
                        &["capture", "recording"],
                        app,
                    ),
                    field(
                        "Open at login",
                        "Start Nexus when you sign in to this computer.",
                        "open-at-login",
                        &["startup", "launch", "boot", "automatic"],
                        app,
                    ),
                    field(
                        "Menu bar only",
                        "Keep Nexus in the menu bar without a Dock icon.",
                        "menu-bar-only",
                        &["tray", "dock", "icon"],
                        app,
                    ),
                    field(
                        "Follow the agent's edits",
                        "Changes opens on each file the agent edits.",
                        "follow-edits",
                        &["changes", "diff", "auto open", "side pane", "follow"],
                        app,
                    ),
                    field(
                        "Watch pull requests",
                        "Check each session's pull request in the background and tell you what needs fixing.",
                        "watch-pull-requests",
                        &[
                            "pull request",
                            "watch",
                            "checks",
                            "notifications",
                            "needs you",
                            "ci",
                        ],
                        app,
                    ),
                    field(
                        "Settle merged sessions",
                        "A session whose pull request merged moves to Settled on its own.",
                        "settle-merged",
                        &["pull request", "merged", "settle", "settled", "auto settle", "sidebar"],
                        app,
                    ),
                    field(
                        "Archive merged sessions",
                        "A session whose pull request merged goes to Archived, not Settled.",
                        "archive-merged",
                        &[
                            "pull request",
                            "merged",
                            "archive",
                            "settled",
                            "auto archive",
                            "sidebar",
                        ],
                        app,
                    ),
                    field(
                        "Credit Nexus as co-author",
                        "Adds a Co-authored-by: Nexus line to commits made in Nexus sessions.",
                        "commit-co-author",
                        &["co-author", "coauthor", "commit", "trailer", "git", "attribution"],
                        app,
                    ),
                    field(
                        "Desktop updates",
                        "Check your app version and available updates.",
                        "desktop-updates",
                        &["update", "upgrade", "version", "channel", "release"],
                        app,
                    ),
                    field(
                        "Shared memory",
                        "See and manage notes your coding agents share, for all projects or one repository.",
                        "shared-memory",
                        &[
                            "memory",
                            "remember",
                            "recall",
                            "import",
                            "export",
                            "notes",
                            "all projects",
                        ],
                        S::Page(PageId::SharedMemory),
                    ),
                    field(
                        "History",
                        "Find conversations from coding agents on this computer.",
                        "history",
                        &["local sessions", "terminal", "resume", "local conversations"],
                        S::Page(PageId::LocalSessions),
                    ),
                ]);
                fields
            }
            Dest::Privacy => vec![
                field(
                    "Show conversations from other apps",
                    "Choose whether Nexus reads local agent conversation titles and folders. Off by default.",
                    "local-session-history",
                    &[
                        "history",
                        "discover",
                        "scan",
                        "local sessions",
                        "isolation",
                        "separate",
                        "claude",
                        "codex",
                    ],
                    S::Page(PageId::Privacy),
                ),
                field(
                    "Let other apps use Code sessions",
                    "Review access for scripts, the nexus CLI and other agents.",
                    "outside-access",
                    &["outside access", "revoke", "consent", "permissions"],
                    S::Page(PageId::Privacy),
                ),
            ],
            Dest::Subscriptions => vec![
                field(
                    "Plan usage",
                    "Your Claude and ChatGPT accounts on this computer, and how much of each plan is used.",
                    "plan-usage",
                    &["quota", "limits", "claude max", "chatgpt"],
                    S::Page(PageId::Agents),
                ),
                account_field(
                    "Codex routing",
                    "Choose whether Nexus or your ChatGPT plan pays for Codex.",
                    CODEX_ROUTING,
                    &["openai", "route", "gateway"],
                    S::Page(PageId::Agents),
                ),
                account_field(
                    "Claude Code routing",
                    "Choose whether Nexus or your Claude plan pays for Claude Code.",
                    CLAUDE_ROUTING,
                    &["anthropic", "route", "gateway"],
                    S::Page(PageId::Agents),
                ),
            ],
            Dest::Policy => {
                let policy = S::Page(PageId::Policy);
                vec![
                    field(
                        "Chat default model",
                        "The default model for new chats.",
                        "default-model-chat",
                        &[],
                        policy,
                    ),
                    field(
                        "Claude Code default model",
                        "The default model for Claude Code.",
                        "default-model-claude",
                        &[],
                        policy,
                    ),
                    field(
                        "Codex default model",
                        "The default model for Codex.",
                        "default-model-codex",
                        &[],
                        policy,
                    ),
                    field(
                        "Web search",
                        "Let people turn on web search in a chat.",
                        "web-search",
                        &["internet", "browse", "online", "sources"],
                        policy,
                    ),
                    field(
                        "Model that searches",
                        "Pick the model that runs every chat's web search.",
                        "web-search-model-row",
                        &["search model", "cheapest", "pin"],
                        policy,
                    ),
                    field(
                        "Agents on personal plans",
                        "Let people use their own Claude or ChatGPT plan.",
                        "personal-agent-plans",
                        &["subscriptions", "licenses", "allow personal"],
                        policy,
                    ),
                ]
            }
            Dest::Integrations => vec![
                field(
                    "Connectors",
                    "Tools available through Nexus, their accounts, and who can use them.",
                    "connectors",
                    &[
                        "integrations",
                        "connections",
                        "connected accounts",
                        "oauth",
                        "agent writes",
                        "linear",
                        "github",
                        "slack",
                        "jira",
                        "notion",
                    ],
                    S::Page(PageId::Connectors),
                ),
                field(
                    "MCP servers",
                    "The built-in Nexus server and additional servers for your coding agents.",
                    "mcp-servers",
                    &["model context protocol", "tools"],
                    S::Page(PageId::Mcp),
                ),
            ],
            Dest::Skills => vec![
                field(
                    "Browse",
                    "Find setups, MCP servers, themes and bots that people publish on Nexus, and add them.",
                    "browse",
                    &[
                        "catalog",
                        "explore",
                        "marketplace",
                        "plugins",
                        "install",
                        "discover",
                        "staff picks",
                    ],
                    S::Page(PageId::Browse),
                ),
                field(
                    "Instructions",
                    "What every cloud agent session Nexus starts for you reads first.",
                    "instructions",
                    &["claude.md", "agents.md", "system prompt", "personal instructions"],
                    S::Page(PageId::Instructions),
                ),
                field(
                    "Bring your setup",
                    "Import skills, instructions and MCP servers from Claude Code, Cursor and Codex.",
                    "import-setup",
                    &[
                        "import",
                        "claude code",
                        "cursor",
                        "codex",
                        "migrate",
                        "switch",
                        "cursorrules",
                    ],
                    S::Page(PageId::ImportSetup),
                ),
            ],
            Dest::General => {
                let general = S::Page(PageId::General);
                vec![
                    field(
                        "Organization logo",
                        "The image shown in the account switcher and shared pages.",
                        "org-logo",
                        &["picture", "icon", "avatar", "branding"],
                        general,
                    ),
                    field(
                        "Organization name",
                        "The name shown to organization members.",
                        "org-name",
                        &["rename", "company", "workspace"],
                        general,
                    ),
                    field(
                        "Organization address",
                        "The address for your organization's pages.",
                        "org-address",
                        &["slug", "url"],
                        general,
                    ),
                    field(
                        "Approvals and requests for changes",
                        "Let automated reviewers approve or block pull requests.",
                        "review-events",
                        &[
                            "code review",
                            "nexus review",
                            "approve",
                            "request changes",
                            "pull request",
                        ],
                        general,
                    ),
                    field(
                        "Synced coding sessions",
                        "Choose what leaves a person's computer when coding sessions sync.",
                        "synced-sessions",
                        &[
                            "sync",
                            "encryption",
                            "recovery key",
                            "content policy",
                            "privacy",
                            "devices",
                        ],
                        general,
                    ),
                ]
            }
            Dest::Data => {
                vec![
                    field(
                        "Sharing and pages",
                        "Public links, email domains, expiry, and shared code sources.",
                        "sharing-settings",
                        &[
                            "external",
                            "artifacts",
                            "share",
                            "expiration",
                            "public pages",
                            "public links",
                            "readers",
                            "continue chat",
                        ],
                        S::Page(PageId::General),
                    ),
                    field(
                        "Chat retention",
                        "How long chats are kept.",
                        "retention-days",
                        &["delete", "retention", "days", "privacy"],
                        S::Page(PageId::General),
                    ),
                ]
            }
            Dest::ApiKeys if visibility.signed_out => vec![field(
                "API Explorer",
                "Call Gateway's endpoints with your access, and see each request and answer.",
                "api-explorer",
                &["api explorer", "request"],
                S::Page(PageId::ApiExplorer),
            )],
            // The Assistant's own views: search finds them, and each opens inside Settings.
            Dest::Assistant => AssistantPart::ALL
                .into_iter()
                .map(|part| Field {
                    account: None,
                    label: part.title(),
                    description: part.description(),
                    anchor: part.anchor(),
                    keywords: part.keywords(),
                    section: Some(S::AssistantView(part)),
                })
                .collect(),
            Dest::ConnectorRules => {
                let rules = S::Page(PageId::ConnectorRules);
                vec![
                    field(
                        "Who can use each connector",
                        "Turn a connector off, let people connect their own account, or lend the organization's.",
                        "who-can-use",
                        &["availability", "organization account", "teams", "turn off"],
                        rules,
                    ),
                    field(
                        "Changes from chat",
                        "Let agents in chat change things through connectors, and see each module's write grants.",
                        "agent-writes",
                        &["agent writes", "write grants", "chat writes"],
                        rules,
                    ),
                ]
            }
            _ => Vec::new(),
        }
    }
}

/// How wide a settings section's content is. Every form shares one width, so the title and the left edge stay put
/// between sections. Only a section that draws a table of fixed columns is wider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsWidth {
    Form,
    Table,
}

impl SettingsWidth {
    /// The content width in points, without the gutters that the settings shell adds.
    pub fn points(self) -> f32 {
        use crate::kit as ui;
        match self {
            SettingsWidth::Form => ui::SETTINGS_COLUMN,
            SettingsWidth::Table => ui::PLACE_WIDTH - 2. * ui::PAGE_GUTTER,
        }
    }
}

impl SettingsSection {
    /// Tables and connector galleries use the wider Settings column.
    pub fn width(self) -> SettingsWidth {
        match self {
            S::Page(
                PageId::Members
                | PageId::Teams
                | PageId::Audit
                | PageId::Repositories
                | PageId::Connectors
                | PageId::ConnectorRules,
            ) => SettingsWidth::Table,
            _ => SettingsWidth::Form,
        }
    }

    pub fn content_width(self) -> f32 {
        self.width().points()
    }

    /// The destination whose page draws it. API Explorer sits under Keys: this build's own page, linked from there.
    pub fn dest(self) -> Dest {
        match self {
            S::GatewayLink(dest) => dest,
            S::AssistantView(_) => Dest::Assistant,
            S::Page(PageId::ApiExplorer) => Dest::ApiKeys,
            // Plan usage is part of the Agents section now.
            S::Page(PageId::Subscriptions) => Dest::Subscriptions,
            S::Page(PageId::Usage) => Dest::Usage,
            section => Dest::ALL
                .into_iter()
                .find(|dest| dest.sections().contains(&section))
                .unwrap_or(Dest::Preferences),
        }
    }

    /// The stable ID of its section on the page (`/settings/computer#servers`).
    pub fn anchor(self) -> &'static str {
        match self {
            S::Appearance => "appearance",
            S::LocalProviders => "local-providers",
            S::Notifications => "notifications",
            S::Shortcuts => "shortcuts",
            S::ApiKeys => "api-keys",
            S::Account => "account",
            S::GatewayLink(dest) => dest.slug(),
            S::Assistant => "assistant",
            S::AssistantView(part) => part.anchor(),
            S::Page(PageId::Gateways) => "gateways",
            S::Page(PageId::Worktrees) => "worktrees",
            S::Page(PageId::Hooks) => "hooks",
            S::Page(PageId::Servers) => "servers",
            S::Page(PageId::Cloud) => "cloud",
            S::Page(PageId::DesktopApp) => "app",
            S::Page(PageId::LocalSessions) => "history",
            S::Page(PageId::Subscriptions) => "plan-usage",
            S::Page(PageId::Agents) => "agents",
            S::Page(PageId::Mcp) => "mcp-servers",
            S::Page(PageId::Connectors) => "connectors",
            S::Page(PageId::ApiExplorer) => "api-explorer",
            S::Page(id) => id.web_path().rsplit('/').next().unwrap_or_default(),
        }
    }

    /// Its tab's name on its page. "Gateway" stays out of the words.
    pub fn section_title(self) -> &'static str {
        match self {
            S::Appearance => "Appearance",
            S::Notifications => "Notifications",
            S::Shortcuts => "Shortcuts",
            S::Page(PageId::Gateways) => "Connection",
            S::Page(PageId::Worktrees) => "Projects",
            S::Page(PageId::Mcp) => "MCP servers",
            S::Page(PageId::Policy) => "Policy",
            S::Page(PageId::Providers) => "Provider keys",
            S::Page(PageId::Servers) => "Servers",
            S::Page(PageId::DesktopApp) => "App",
            S::Page(PageId::LocalSessions) => "History",
            S::Page(PageId::Subscriptions) => "Connected plans",
            S::Page(PageId::Connectors) => "Connectors",
            S::Page(PageId::ConnectorRules) => "Connectors",
            S::Page(PageId::Agents) => AGENTS_PAGE,
            other => other.label(),
        }
    }
}

/// The section an address opens: `/settings/computer#servers`, an old page (`/settings/mcp`) or a section's old
/// address (`/settings/appearance`). None for an address that is not a section drawn here.
pub fn resolve(path: &str) -> Option<SettingsSection> {
    if subsessions_anchor(path).is_some() {
        return Some(S::Page(PageId::Subsessions));
    }
    let (page, anchor) = match path.split_once('#') {
        Some((page, anchor)) => (page, Some(anchor)),
        None => (path, None),
    };
    let page = format!("/{}", page.trim_matches('/'));
    // An old page drawn here as a section keeps its own section.
    if let Some(id) = PageId::from_web_path(&page).filter(|id| !id.is_place()) {
        // Plan usage is part of Agents and plans now.
        let id = if id == PageId::Subscriptions {
            PageId::Agents
        } else {
            id
        };
        let section = S::Page(id);
        if anchor.is_none() || section.dest().sections().len() < 2 {
            return Some(section);
        }
    }
    // Cloud and Servers left This computer for Cloud machines; their old anchors open them there.
    if page == "/settings/computer" {
        match anchor {
            Some("servers") => return Some(S::Page(PageId::Servers)),
            Some("cloud") => return Some(S::Page(PageId::Cloud)),
            _ => {}
        }
    }
    let legacy = match page.as_str() {
        "/settings/appearance" => Some(S::Appearance),
        "/settings/notifications" => Some(S::Notifications),
        "/settings/shortcuts" => Some(S::Shortcuts),
        "/settings/account" => Some(S::Account),
        _ => None,
    };
    // Account › Assistant's web address is the Assistant's Memory view, which opens beside the chat, not in Settings.
    let dest = Dest::ALL.into_iter().find(|dest| {
        page == format!("/settings/{}", dest.slug())
            || (*dest != Dest::Assistant && page == format!("/{}", dest.web_path()))
            || dest.also().contains(&page.as_str())
    });
    let dest = match (legacy, dest) {
        (Some(section), _) => return Some(section),
        (None, Some(dest)) => dest,
        (None, None) => return None,
    };
    let sections = dest.sections();
    let by_anchor = anchor.and_then(|anchor| {
        sections
            .iter()
            .copied()
            .find(|section| section.anchor() == anchor)
            .or_else(|| {
                dest.fields(&Visibility::all())
                    .into_iter()
                    .find(|field| field.anchor == anchor)
                    .and_then(|field| field.section)
            })
    });
    // A place (Usage) opens in Settings from its row, but its address stays the place's own.
    by_anchor
        .or_else(|| sections.first().copied())
        .filter(|section| dest == Dest::Budgets || !matches!(section, S::Page(id) if id.is_place()))
}

/// The Settings links that normally open elsewhere have an inert page in the local workspace.
pub fn resolve_local_gateway_link(path: &str) -> Option<SettingsSection> {
    let page = path.split(['?', '#']).next()?.trim_matches('/');
    match page {
        "settings/slack" | "settings/connectors/slack" => Some(S::GatewayLink(Dest::Slack)),
        _ => None,
    }
}

/// A part of this build's nav: "You" is about the person and this computer; the
/// second part is the organization's, labelled with its name (or "Personal").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    You,
    Org,
}

/// The rows of each part, in the order the Nexus web app shares. Some destinations sit under another row (`Dest::row`).
pub const YOU_ROWS: [Dest; 11] = [
    Dest::Account,
    Dest::Preferences,
    Dest::Computer,
    Dest::Assistant,
    Dest::Subscriptions,
    Dest::CloudMachines,
    Dest::Integrations,
    Dest::Installed,
    Dest::ApiKeys,
    Dest::Privacy,
    Dest::Referrals,
];
const ORG_ROWS: [Dest; 9] = [
    Dest::General,
    Dest::Members,
    Dest::Policy,
    Dest::CloudPolicy,
    Dest::ConnectorRules,
    Dest::Skills,
    Dest::Repositories,
    Dest::Usage,
    Dest::Audit,
];

impl Dest {
    /// Its name in this build's nav, page titles and search, where it differs from the shared label (which the
    /// parity tests keep equal to the Nexus app's).
    pub fn title(self) -> &'static str {
        match self {
            Dest::Computer => "This computer",
            Dest::Subscriptions => "Agents and plans",
            Dest::ApiKeys => "API keys",
            Dest::Members => "People",
            Dest::Policy => "Model access",
            Dest::Audit => "Audit log",
            Dest::ConnectorRules => "Connectors",
            other => other.label(),
        }
    }

    /// Its nav row's name, where a row holds several pages and says so: Developer holds API keys and Developer
    /// apps, Privacy and devices holds both, Integrations and Slack holds the connector rules and Slack, Usage and
    /// billing holds Usage, Budgets and Billing. The page keeps its own title.
    pub fn row_title(self) -> &'static str {
        match self {
            Dest::ApiKeys => "Developer",
            Dest::Privacy => "Privacy and devices",
            Dest::ConnectorRules => "Integrations and Slack",
            Dest::Usage => "Usage and billing",
            other => other.title(),
        }
    }

    /// The nav row that holds it: People holds Teams, Model access holds Providers, Usage holds Budgets (its
    /// Limits tab) and Billing, General holds Data (sharing and retention) and Design (its Branding row), This
    /// computer holds Local providers and Keep awake, Developer (API keys) holds Developer apps, Privacy holds
    /// Devices, and Integrations and Slack holds Slack.
    pub fn row(self) -> Dest {
        match self {
            Dest::KeepAwake | Dest::Schedules | Dest::LocalProviders => Dest::Computer,
            Dest::Developer => Dest::ApiKeys,
            Dest::Devices => Dest::Privacy,
            Dest::Slack => Dest::ConnectorRules,
            Dest::Billing => Dest::Usage,
            Dest::Teams => Dest::Members,
            Dest::Providers => Dest::Policy,
            Dest::Budgets => Dest::Usage,
            Dest::Data | Dest::Design => Dest::General,
            other => other,
        }
    }

    /// The destinations whose sections this row holds, in order. Their sections are its sub-rows in the nav.
    pub fn tabs(self, visibility: &Visibility) -> Vec<Dest> {
        let tabs: &[Dest] = match self {
            Dest::Computer => &[Dest::Computer, Dest::LocalProviders, Dest::KeepAwake, Dest::Schedules],
            Dest::ApiKeys => &[Dest::ApiKeys, Dest::Developer],
            Dest::Privacy => &[Dest::Privacy, Dest::Devices],
            Dest::ConnectorRules => &[Dest::ConnectorRules, Dest::Slack],
            Dest::Usage => &[Dest::Usage, Dest::Billing],
            Dest::Members => &[Dest::Members, Dest::Teams],
            Dest::Policy => &[Dest::Policy, Dest::Providers],
            Dest::General => &[Dest::General, Dest::Design],
            _ => return vec![self],
        };
        tabs.iter()
            .copied()
            .filter(|dest| *dest == self || dest.visible(visibility))
            .collect()
    }

    /// The sections of this row's destinations, in order. With more than one, each is a sub-row under the row in
    /// the nav (Preferences: Appearance, Notifications, Shortcuts).
    pub fn nav_sections(self, visibility: &Visibility) -> Vec<SettingsSection> {
        self.tabs(visibility)
            .into_iter()
            .flat_map(|dest| dest.sections().iter().copied())
            .collect()
    }
}

/// A place the nav's keyboard cursor can stand: a row, or a sub-row of the open row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavItem {
    Row(Dest),
    Section(SettingsSection),
}

/// The nav's rows in order, with the sub-rows of the row that holds `open` under it.
pub fn nav_items(visibility: &Visibility, open: Dest) -> Vec<NavItem> {
    let mut items = Vec::new();
    for dest in layout(visibility).into_iter().flat_map(|(_, rows)| rows) {
        items.push(NavItem::Row(dest));
        let sections = dest.nav_sections(visibility);
        if open.row() == dest && sections.len() > 1 {
            items.extend(sections.into_iter().map(NavItem::Section));
        }
    }
    items
}

/// This build's nav: its two parts and the rows this account sees in each.
pub fn layout(visibility: &Visibility) -> Vec<(Part, Vec<Dest>)> {
    // A row this account cannot see still leaves its first visible tab as a row: Billing without Usage, Slack
    // without the connector rules.
    let shown = |rows: &[Dest]| -> Vec<Dest> {
        rows.iter()
            .filter_map(|row| {
                if *row == Dest::Account || row.visible(visibility) {
                    return Some(*row);
                }
                row.tabs(visibility).into_iter().find(|tab| tab != row)
            })
            .collect()
    };
    [(Part::You, shown(&YOU_ROWS)), (Part::Org, shown(&ORG_ROWS))]
        .into_iter()
        .filter(|(_, rows)| !rows.is_empty())
        .collect()
}

/// The rows of the nav this account sees, group by group; empty groups drop out.
pub fn nav(visibility: &Visibility) -> Vec<(Group, Vec<Dest>)> {
    Group::ALL
        .into_iter()
        .map(|group| {
            let rows: Vec<Dest> = Dest::ALL
                .into_iter()
                .filter(|dest| {
                    dest.group() == group
                        && (dest.visible(visibility) || (visibility.signed_out && *dest == Dest::Account))
                })
                .collect();
            (group, rows)
        })
        .filter(|(_, rows)| !rows.is_empty())
        .collect()
}

/// Resolve Subsessions fields and their older Projects & worktrees addresses.
fn subsessions_anchor(path: &str) -> Option<&'static str> {
    let path = path.trim_matches('/');
    let anchor = match path.split_once('#') {
        Some(("settings" | "settings/computer" | "settings/worktrees" | "settings/subsessions", anchor)) => anchor,
        Some(_) => return None,
        None => path,
    };
    match anchor {
        "subsessions" | "session-starts" | "crew-spend-cap" => Some("subsessions"),
        "watch-notice-limit" => Some("watch-notice-limit"),
        _ => None,
    }
}

/// Resolve a known field independently of the caller's permissions. Visibility controls discovery, not routing.
pub fn resolve_field(path: &str) -> Option<(SettingsSection, &'static str)> {
    if let Some(field) = subsessions_anchor(path) {
        return Some((S::Page(PageId::Subsessions), field));
    }
    let (page, anchor) = path.split_once('#').unwrap_or((path, ""));
    let dest = Dest::ALL.into_iter().find(|dest| {
        page.trim_matches('/') == format!("settings/{}", dest.slug())
            || dest
                .also()
                .iter()
                .any(|alias| alias.trim_matches('/') == page.trim_matches('/'))
    })?;
    // An Assistant view is a place of its own, not a field to scroll to: `resolve` opens it.
    if dest == Dest::Assistant {
        return None;
    }
    if dest == Dest::Budgets && matches!(anchor, "" | "usage-limits" | "usage-limit") {
        return Some((S::Page(PageId::Usage), "usage-limits"));
    }
    let anchor = if anchor.is_empty() { dest.target()? } else { anchor };
    dest.fields(&Visibility::all())
        .into_iter()
        .find(|field| field.anchor == anchor)
        .and_then(|field| field.section.map(|section| (section, field.anchor)))
}
