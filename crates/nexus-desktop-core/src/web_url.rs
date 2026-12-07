//! URLs for the web app and its organization pages.

use nexus_client::url::enc;

/// Nexus UI's site: its URL without a trailing `/` or `/app`, as `desktopLinkOrigins` makes `ui`.
pub fn site(ui_url: &str) -> String {
    let ui = ui_url.trim_end_matches('/');
    ui.strip_suffix("/app").unwrap_or(ui).to_string()
}

/// The organization's pages in Nexus UI: `<site>/app/<org>`, as `appPath(org)`.
pub fn org_base(ui_url: &str, org: &str) -> String {
    format!("{}/app/{}", site(ui_url), enc(org))
}

/// The sign-in methods on Nexus UI's account page: `<site>/app/settings/account#account-methods`. The account page
/// belongs to the person, not to an organization, so the URL has no `<org>`. The web page connects and removes Google,
/// Apple and the email code, because the apps sign in through the web.
pub fn sign_in_methods(ui_url: &str) -> String {
    format!("{}/app/settings/account#account-methods", site(ui_url))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_in_methods_is_the_account_page_on_the_site() {
        let want = "https://nexus.inc/app/settings/account#account-methods";
        for ui in [
            "https://nexus.inc",
            "https://nexus.inc/",
            "https://nexus.inc/app",
            "https://nexus.inc/app/",
        ] {
            assert_eq!(sign_in_methods(ui), want, "{ui}");
        }
    }
}
