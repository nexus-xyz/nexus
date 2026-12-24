//! The sign-in that an app saved, for a local engine that the app starts with `--saved-sign-in <gateway>`. With no app
//! connected, the engine then signs itself in ([`crate::own_account`]). Its schedules, its watched pull requests and
//! the turns that a stop cut go on, as with Nexus for desktop.
//!
//! The token is in the store of the settings' secrets ([`crate::own_mcp::vault`]), under the Gateway's address: the
//! file beside the settings on Linux, and the system's own store on a Mac and Windows, under the service that
//! `NEXUS_DESKTOP_KEYCHAIN_SERVICE` names. The engine only reads it. A store that would have to ask the person first
//! gives nothing, and the engine waits for the app.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nexus_desktop_core::policy::Policy;
use nexus_desktop_core::secrets::Vault;
use nexus_desktop_core::service::unsupported;
use nexus_desktop_core::settings;
use nexus_desktop_core::settings_file::SettingsFile;

use crate::own_account::{Org, Saved, Source};
use crate::server::SignInBody;

struct SavedSignIn {
    gateway: String,
    vault: Vault,
    policy: fn() -> Policy,
}

/// The engine in this process may sign in with what is saved for `gateway`. A source that the app's binary set first
/// stays. It keeps running with no app connected while the person wants it, and the app is still installed.
pub(crate) fn serve(gateway: &str, settings: SettingsFile, app: Option<PathBuf>) {
    let Some(vault) = crate::local::secrets() else {
        return;
    };
    crate::local::set_own_account(Arc::new(SavedSignIn {
        gateway: gateway.trim_end_matches('/').to_string(),
        vault: vault.clone(),
        policy: managed,
    }));
    crate::lifetime::set_keep_running(Arc::new(move || {
        settings.load().keep_agents_running != Some(false)
            && unsupported(managed().allow_local_cache).is_none()
            && app.as_deref().is_none_or(Path::exists)
    }));
}

fn managed() -> Policy {
    settings::managed().0
}

impl Source for SavedSignIn {
    fn saved(&self) -> Option<Saved> {
        let token = self.vault.get_unasked(&self.gateway)?;
        (!token.is_empty()).then(|| Saved {
            gateway: self.gateway.clone(),
            token: token.into(),
        })
    }

    /// The accounts, the branch prefix and the MCP servers come from the settings, as for an app's `signInEngine`.
    fn sign_in(&self, saved: &Saved, org: &Org) -> Option<SignInBody> {
        let policy = (self.policy)();
        let allowed = policy.organization.is_none() || policy.may_switch_to(&org.id, org.slug.as_deref());
        allowed.then(|| SignInBody {
            gateway: saved.gateway.clone(),
            token: saved.token.to_string(),
            scope: org.scope(&saved.gateway),
            device_key: None,
            mcp: None,
            accounts: None,
            branch_prefix: None,
        })
    }

    fn may_remember(&self) -> bool {
        (self.policy)().allow_local_cache
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pinned_organization_is_the_only_one_it_signs_in_to() {
        let signs_in = |policy: fn() -> Policy, id: &str, slug: &str| {
            let gateway = "https://gateway.test";
            let vault = Vault::Memory(Default::default());
            vault.set(gateway, "nxc_saved").expect("saved");
            let source = SavedSignIn {
                gateway: gateway.into(),
                vault,
                policy,
            };
            let org = Org {
                id: id.into(),
                slug: Some(slug.into()),
            };
            source.sign_in(&source.saved().expect("a sign-in"), &org).is_some()
        };
        let pinned = || Policy {
            organization: Some("acme".into()),
            allow_organization_switching: false,
            ..Policy::default()
        };
        assert!(signs_in(pinned, "t_1", "acme"));
        assert!(!signs_in(pinned, "t_2", "personal"));
        assert!(signs_in(Policy::default, "t_2", "personal"));
    }
}
