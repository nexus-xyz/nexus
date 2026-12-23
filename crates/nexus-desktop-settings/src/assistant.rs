//! The Assistant's views, as Settings › Nexus lists them.

use nexus_desktop_values::page_id::PageId;

/// A view that Settings › Assistant lists and opens inside Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    Memory,
    Approvals,
    Watches,
    Vault,
    Privacy,
}

impl Part {
    /// The list's order on Settings › Assistant.
    pub const ALL: [Part; 5] = [Part::Memory, Part::Approvals, Part::Watches, Part::Vault, Part::Privacy];

    pub fn title(self) -> &'static str {
        match self {
            Part::Memory => "Memory",
            Part::Approvals => "Approvals",
            Part::Watches => "Watches",
            Part::Vault => "Passwords and payments",
            Part::Privacy => "Privacy and trust",
        }
    }

    /// Its row's one line on Settings › Assistant, and its search description.
    pub fn description(self) -> &'static str {
        match self {
            Part::Memory => "What it noted about you. Import, export or forget it.",
            Part::Approvals => "What it does freely, what it asks first, and what it always asks.",
            Part::Watches => "Standing instructions. They tell and ask; they never act on their own.",
            Part::Vault => "The logins and the card Nexus may use. It never sees a password or a card number.",
            Part::Privacy => "Revoke all access, and what Nexus can see in each account.",
        }
    }

    /// Its stable anchor under `/settings/assistant`.
    pub fn anchor(self) -> &'static str {
        match self {
            Part::Memory => "memory",
            Part::Approvals => "approvals",
            Part::Watches => "watches",
            Part::Vault => "vault",
            Part::Privacy => "privacy",
        }
    }

    pub fn keywords(self) -> &'static [&'static str] {
        match self {
            Part::Memory => &["memory", "notes", "what nexus knows", "forget", "export", "import"],
            Part::Approvals => &["approvals", "tiers", "asks first", "spend", "learned rules"],
            Part::Watches => &["watches", "standing instructions", "alerts"],
            Part::Vault => &[
                "passwords",
                "payments",
                "vault",
                "logins",
                "card",
                "1password",
                "bitwarden",
                "freeze",
            ],
            Part::Privacy => &["pause", "revoke", "trust", "what it can see", "training", "disconnect"],
        }
    }

    pub fn icon(self) -> gpui_kit::assets::IconName {
        use gpui_kit::assets::IconName as Lucide;
        match self {
            Part::Memory => Lucide::Brain,
            Part::Approvals => Lucide::ShieldCheck,
            Part::Watches => Lucide::Eye,
            Part::Vault => Lucide::KeyRound,
            Part::Privacy => Lucide::Lock,
        }
    }

    /// The Assistant's view that draws it beside the chat.
    pub fn page(self) -> PageId {
        match self {
            Part::Memory => PageId::AgentMemory,
            Part::Approvals => PageId::AgentApprovals,
            Part::Watches => PageId::AgentWatches,
            Part::Vault => PageId::AgentVault,
            Part::Privacy => PageId::AgentPrivacy,
        }
    }

    /// The part a view of the Assistant is, when Settings lists it.
    pub fn of_page(id: PageId) -> Option<Part> {
        Part::ALL.into_iter().find(|part| part.page() == id)
    }
}
