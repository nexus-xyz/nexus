//! The background service's own sign-in, for when it runs with no app connected (nexus-host's `own_account`). The service
//! is this binary, so it reads the sign-in, the settings and the keychain where this build keeps them. It writes none.

use nexus_desktop_core::policy::Policy;
use nexus_desktop_core::secrets::Vault;
use nexus_host::own_account::{Org, Saved, Source};
use nexus_host::server::SignInBody;

/// The sign-in and settings this build saved on this computer.
pub(super) struct SavedByApp;

impl Source for SavedByApp {
    fn saved(&self) -> Option<Saved> {
        saved_in(&crate::keychain::vault(), crate::gateway::app_gateway_url())
    }

    fn sign_in(&self, saved: &Saved, org: &Org) -> Option<SignInBody> {
        if !allowed(crate::managed::policy(), org) {
            return None;
        }
        let sign_in = crate::code_run::service_sign_in(&saved.gateway, &saved.token, &org.scope(&saved.gateway));
        serde_json::from_value(sign_in).ok()
    }

    fn may_remember(&self) -> bool {
        crate::managed::local_cache(crate::managed::policy())
    }
}

/// `gateway`'s sign-in in `vault`, without a keychain dialog: nobody may be at the computer to answer one.
fn saved_in(vault: &Vault, gateway: String) -> Option<Saved> {
    let gateway = gateway.trim_end_matches('/').to_string();
    let token = vault.get_own(&gateway).filter(|token| !token.is_empty())?;
    Some(Saved {
        gateway,
        token: token.into(),
    })
}

/// Whether this computer's policy lets sessions run in `org`: the pinned one when switching is off.
fn allowed(policy: &Policy, org: &Org) -> bool {
    policy.organization.is_none() || policy.may_switch_to(&org.id, org.slug.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GATEWAY: &str = "https://gateway.test";

    /// An older app reads the same file after the service ran.
    #[test]
    fn reading_the_saved_sign_in_leaves_the_file_as_it_was() {
        let dir = tempfile::tempdir().expect("folder");
        let file = dir.path().join("vault.json");
        let text = format!("{{ \"{GATEWAY}\": \"nxc_saved\", \"mcp-servers\": \"{{}}\", \"later\": \"kept\" }}\n");
        std::fs::write(&file, &text).expect("vault");
        let vault = Vault::File(file.clone());

        let saved = saved_in(&vault, format!("{GATEWAY}/")).expect("a sign-in");
        assert_eq!((saved.gateway.as_str(), saved.token.as_str()), (GATEWAY, "nxc_saved"));
        assert!(
            saved_in(&vault, "https://other.test".into()).is_none(),
            "another Gateway's stays there"
        );

        assert_eq!(std::fs::read_to_string(&file).expect("vault"), text);
        assert_eq!(
            std::fs::read_dir(dir.path()).expect("folder").count(),
            1,
            "no second copy"
        );
    }

    #[test]
    fn a_pinned_organization_is_the_only_one_it_signs_in_to() {
        let org = |id: &str, slug: &str| Org {
            id: id.into(),
            slug: Some(slug.into()),
        };
        let pinned = Policy {
            organization: Some("acme".into()),
            allow_organization_switching: false,
            ..Policy::default()
        };
        assert!(allowed(&pinned, &org("t_1", "acme")));
        assert!(!allowed(&pinned, &org("t_2", "personal")));
        assert!(allowed(&Policy::default(), &org("t_2", "personal")));
    }
}
