//! The project menu's GitHub section when it has no repositories to list: still reading them, GitHub not connected
//! (a quiet row whose Connect starts the GitHub connector's own sign-in), or a real failure (the red ✕ and Try
//! again). Connect runs the same OAuth start as Settings › Connections (`pages::oauth_request`), and opens the GitHub
//! card there when this Gateway has no OAuth for it.

use std::time::Duration;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{Workspace, glyph};
use crate::gateway::Verb;
use crate::pages::PageId;
use crate::palette::Palette;
use crate::setup::{Fix, SetupLine, Tone};

/// The connector Settings › Connections lists, whose sign-in Connect starts.
pub(super) const CONNECTOR: &str = "github";

/// This row's fix, by key: one key for its Connect and for the page a refused sign-in opens.
const KEY: &str = "project:github";

/// How often, and how many times, the menu reads the connections while the browser is open: five minutes.
const EVERY: Duration = Duration::from_secs(3);
const TRIES: usize = 100;

/// What the GitHub section shows in place of its repositories.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum GitHubNote {
    Reading,
    NotConnected,
    Failed(SharedString),
}

/// The note for the repositories' read: None once they are listed, or when this build runs no cloud.
pub(super) fn github_note(read: Option<Result<(), SharedString>>, cloud: bool) -> Option<GitHubNote> {
    match read {
        None if cloud => Some(GitHubNote::Reading),
        None | Some(Ok(())) => None,
        Some(Err(error)) if error.as_ref() == crate::cloud::GITHUB_NOT_CONNECTED => Some(GitHubNote::NotConnected),
        Some(Err(error)) => Some(GitHubNote::Failed(error)),
    }
}

/// The Connect row's words: what is missing and the action, or the wait while the browser is open.
pub(super) fn connect_words(waiting: bool) -> (&'static str, Option<&'static str>) {
    if waiting {
        ("Waiting for GitHub in your browser…", None)
    } else {
        ("GitHub isn't connected", Some("Connect"))
    }
}

/// The fix behind Connect: start the GitHub connector's sign-in here, as Settings › Connections does.
pub(super) fn connect_fix(start: impl Fn(&mut Window, &mut App) + 'static) -> Fix {
    Fix::act(start)
}

/// Where a Connect that cannot start here goes: Settings › Connections on the GitHub card, not Settings › Cloud.
pub(super) fn github_card() -> Fix {
    match crate::pages::row_anchor(CONNECTOR) {
        Some(anchor) => Fix::open_at(PageId::Connectors, anchor),
        None => Fix::open(PageId::Connectors),
    }
}

impl Workspace {
    pub(super) fn render_github_note(&self, note: GitHubNote, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        match note {
            GitHubNote::Reading => div()
                .px(px(10.))
                .py(px(6.))
                .text_size(px(12.))
                .text_color(palette.faint)
                .child("Reading your repositories from GitHub…")
                .into_any_element(),
            GitHubNote::NotConnected => self.github_connect_row(palette, cx),
            GitHubNote::Failed(error) => {
                let this = cx.entity().downgrade();
                let again = Fix::act(move |window, cx| {
                    if let Err(error) = this.update(cx, |this, cx| this.load_cloud_repos(window, cx)) {
                        eprintln!("nexus-desktop-gpui: GitHub repositories: {error}");
                    }
                });
                let line = SetupLine::new(
                    "project:github-repos",
                    Lucide::X,
                    "GitHub didn't list your repositories.",
                )
                .tone(Tone::Failed)
                .why(error)
                .fix("Try again", again);
                div()
                    .px(px(4.))
                    .py(px(2.))
                    .child(line.render(&self.fixer(cx), palette, cx))
                    .into_any_element()
            }
        }
    }

    /// "GitHub isn't connected" and Connect, which starts the GitHub connector's sign-in in the browser. While that
    /// waits, the row says so. The menu reads the repositories again once the account lands.
    fn github_connect_row(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let fixer = self.fixer(cx);
        let waiting = self.cloud_ui.github_connecting;
        let (what, action) = connect_words(waiting);
        let this = cx.entity().downgrade();
        let connect = connect_fix(move |window, cx| {
            if let Err(error) = this.update(cx, |this, cx| this.connect_github(window, cx)) {
                eprintln!("nexus-desktop-gpui: connect GitHub: {error}");
            }
        });
        h_flex()
            .id("launch-github-connect")
            .w_full()
            .h(px(30.))
            .px(px(10.))
            .gap(px(10.))
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|style| super::menu_item_hover(style, palette))
            .child(glyph(Lucide::Github, palette.icon).size(px(15.)).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .text_size(px(13.5))
                    .text_color(palette.muted)
                    .child(what),
            )
            .when_some(action, |row, action| {
                row.child(
                    h_flex()
                        .flex_none()
                        .gap(px(2.))
                        .text_size(px(12.5))
                        .text_color(palette.muted)
                        .child(action)
                        .child(glyph(Lucide::ChevronRight, palette.icon).size(px(13.))),
                )
            })
            // Not a listener: the fix updates the workspace itself.
            .on_click(move |_, window, cx| fixer.run(KEY.into(), connect.clone(), window, cx))
            .into_any_element()
    }

    /// Connect GitHub: start the GitHub connector's own sign-in in the browser, as Settings › Connections does
    /// (`pages::oauth_request`), then wait for the account and read the repositories and the cloud setup again.
    /// Without OAuth for `github` here, Settings › Connections opens on the GitHub card.
    pub(super) fn connect_github(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Connecting is an account action: signed out, there is no account to connect GitHub to.
        let Some(account_gateway) = self.account_gateway() else {
            return;
        };
        self.cloud_ui.github_connecting = true;
        // How many GitHub accounts calls can use now: one more, once the browser finishes, is the sign-in's (the
        // connectors page waits by the same rule).
        let before = account_gateway.request(Verb::Get, nexus_client::connectors::CONNECTIONS.into(), None);
        let start = crate::pages::oauth_request(&account_gateway, CONNECTOR, "user");
        // One wait at a time: a second press replaces the first.
        let watch = cx.spawn_in(window, async move |this, cx| {
            let before = before
                .await
                .map_or(0, |answer| crate::pages::usable_accounts(&answer, CONNECTOR));
            let page = crate::pages::authorize_url(start.await);
            let opened = this.update_in(cx, |this, window, cx| match page {
                Ok(url) => crate::external_link::open(&url, cx),
                // No OAuth here (a key form), or Gateway refused it: the GitHub card in Settings › Connections.
                Err(error) => {
                    eprintln!("nexus-desktop-gpui: GitHub OAuth: {error}");
                    let fix = github_card();
                    this.run_setup_fix(KEY.into(), fix, window, cx);
                }
            });
            if opened.is_err() {
                return;
            }
            for _ in 0..TRIES {
                cx.background_executor().timer(EVERY).await;
                // A sign-out while waiting ends the wait: the account GitHub would join is gone.
                let Ok(Some(read)) = this.update(cx, |this, _| {
                    this.account_gateway()
                        .map(|gateway| gateway.request(Verb::Get, nexus_client::connectors::CONNECTIONS.into(), None))
                }) else {
                    return;
                };
                if let Ok(answer) = read.await
                    && crate::pages::usable_accounts(&answer, CONNECTOR) > before
                {
                    let read_again = this.update_in(cx, |this, window, cx| this.github_connected(window, cx));
                    if read_again.is_err() {
                        return;
                    }
                    return;
                }
            }
            // Five minutes and no account: Connect offers again.
            let gave_up = this.update(cx, |this, cx| {
                this.cloud_ui.github_connecting = false;
                cx.notify();
            });
            if let Err(error) = gave_up {
                eprintln!("nexus-desktop-gpui: wait for GitHub: {error}");
            }
        });
        self.cloud_ui.github_watch = Some(watch);
        cx.notify();
    }

    /// GitHub is connected: the repositories and the cloud setup are read again, and New project's dialog reads the
    /// repositories it marks.
    fn github_connected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cloud_ui.github_connecting = false;
        self.load_cloud_repos(window, cx);
        self.load_cloud_account(window, cx);
        if let Some((dialog, _)) = &self.groups.new_project {
            dialog.update(cx, |dialog, cx| dialog.read_seen_again(cx));
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn no_github_sign_in_is_a_quiet_row_not_an_error() {
        let missing = Some(Err(SharedString::from(crate::cloud::GITHUB_NOT_CONNECTED)));
        assert_eq!(github_note(missing, true), Some(GitHubNote::NotConnected));
    }

    #[test]
    fn a_real_failure_stays_a_failure() {
        let failed = Some(Err(SharedString::from("GitHub answered 502")));
        assert_eq!(
            github_note(failed, true),
            Some(GitHubNote::Failed("GitHub answered 502".into()))
        );
        assert_eq!(github_note(None, true), Some(GitHubNote::Reading));
        assert_eq!(github_note(None, false), None);
        assert_eq!(github_note(Some(Ok(())), true), None);
    }

    /// Connect starts the GitHub connector's own sign-in here, as Settings › Connections does; the way back is the
    /// GitHub card in Settings › Connections, not Settings › Cloud.
    #[test]
    fn connect_starts_the_github_connectors_sign_in_not_cloud_settings() {
        assert_eq!(CONNECTOR, "github", "the connector whose sign-in starts");
        let fix = connect_fix(|_, _| {});
        assert!(
            matches!(fix, Fix::Do { .. }),
            "Connect runs the connector's sign-in in this window: {fix:?}"
        );
        let Fix::Open { page, focus, .. } = github_card() else {
            panic!("a sign-in that cannot start opens a Settings page");
        };
        assert_eq!(page, PageId::Connectors);
        assert_eq!(focus, Some("connector-github"));
    }

    #[test]
    fn the_row_says_it_waits_while_the_browser_is_open() {
        assert_eq!(connect_words(false), ("GitHub isn't connected", Some("Connect")));
        assert_eq!(connect_words(true), ("Waiting for GitHub in your browser…", None));
    }
}
