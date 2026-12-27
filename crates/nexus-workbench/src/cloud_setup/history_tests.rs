use std::sync::Arc;

use futures::future::BoxFuture;

use super::*;
use crate::clone::{self, GithubAuth, Progress};
use crate::cloud_setup::tests::{dir, sibling};
use crate::cloud_setup::{Checkout, Sibling, Start, TokenError, TokenSource, siblings};

/// A token source that answers its own name, so a test sees whose it is.
struct Named(&'static str);

impl TokenSource for Named {
    fn token(&self) -> BoxFuture<'static, Result<String, TokenError>> {
        let name = self.0;
        Box::pin(async move { Ok(name.to_string()) })
    }
}

fn whose(setup: &Setup, folder: &Path) -> Option<String> {
    let tokens = setup.history_tokens();
    let token = tokens.of(folder)?;
    futures::executor::block_on(token.source.token()).ok()
}

fn named_sibling(repo: &str, name: &'static str) -> Sibling {
    Sibling {
        repo: repo.into(),
        token: Arc::new(Named(name)),
        checkout: Checkout::default(),
    }
}

fn claimed(home: &Path) -> (Setup, Option<Start>) {
    let setup = Setup::default();
    setup.set_siblings(vec![
        named_sibling("acme/api", "acme"),
        named_sibling("other/api", "other"),
    ]);
    let start = setup.claim(
        "acme/web",
        home.join(".nexus/setup.json"),
        Arc::new(Named("primary")),
        home,
    );
    (setup, start)
}

/// Two repositories want one folder, and the first one listed fails to clone: the folder is the second's, so its
/// history fetch asks the second's token source, also once the host restarted during the setup script.
#[test]
fn a_folder_asks_the_token_of_the_repository_that_cloned_into_it() {
    let home = dir("history-token-owner");
    let (setup, start) = claimed(&home);
    assert_eq!(start, Some(Start::Clone));
    let primary = home.join("web");
    std::fs::create_dir_all(primary.join(".git")).unwrap_or_else(|e| panic!("{e}"));
    setup.cloning_at(&primary);
    setup.cloned_into(&primary, "acme/web");

    let auth = || GithubAuth::new("ghs_secret123").unwrap_or_else(|| panic!("plain"));
    // The first clone of the folder fails, as `acme/api`'s does; the second, `other/api`'s, takes it.
    let tried = home.join("first-tried");
    let fetch = |_: &clone::Plan, dest: &Path, _: &str, _: &GithubAuth, _: &dyn Fn(Progress)| {
        if !tried.exists() {
            std::fs::write(&tried, "").map_err(|e| e.to_string())?;
            return Err("could not clone".to_string());
        }
        std::fs::create_dir_all(dest.join(".git")).map_err(|e| e.to_string())
    };
    let wanted = [
        sibling("acme/api", Checkout::default(), Ok(auth())),
        sibling("other/api", Checkout::default(), Ok(auth())),
    ];
    siblings::tests::clone_siblings(&setup, &wanted, "~", &home, "", &fetch);
    let api = home.join("api");
    assert_eq!(whose(&setup, &api).as_deref(), Some("other"));
    assert_eq!(whose(&setup, &primary).as_deref(), Some("primary"));

    // The host restarts while the setup script runs.
    setup.setting_up(&primary);
    let (restarted, start) = claimed(&home);
    assert_eq!(start, Some(Start::SetupAt(primary.clone())));
    assert_eq!(whose(&restarted, &api).as_deref(), Some("other"));
    let _ = std::fs::remove_dir_all(&home);
}
