use std::sync::Arc;

use futures::future::BoxFuture;
use nexus_client::{Client, ClientOptions};
use serde_json::json;

use super::*;
use crate::store::Store;
use crate::{Config, Host, Launch, LaunchRequest, ProcessEnd};

struct SignedIn(Client);

impl Host for SignedIn {
    fn bots_gateway(&self) -> Option<Client> {
        Some(self.0.clone())
    }
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        Box::pin(async { Err("no process".into()) })
    }
    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn emit(&self, _: crate::Emit) {}
    fn price(&self, _: &str, _: &crate::event::Usage) -> Option<f64> {
        None
    }
    fn top_price(&self, _: &crate::event::Usage) -> Option<f64> {
        None
    }
}

/// Acme connected its own GitHub account, and nothing else.
fn linked() -> Value {
    json!({
        "installations": [{"id": "10", "account": "Acme", "accountType": "Organization"}],
        "repositories": [
            {"id": "10:1", "fullName": "Acme/App"},
            {"id": "10:2", "fullName": "acme/api"},
            // It moved to another owner, and one whose installation is gone.
            {"id": "10:5", "fullName": "stranger/moved"},
            {"id": "99:6", "fullName": "gone/app"}
        ]
    })
}

struct Computer {
    root: tempfile::TempDir,
    workbench: Workbench,
}

impl Computer {
    /// Signed in to a Gateway that answers the list of repositories with `answer`.
    async fn new(answer: (u16, Value)) -> Self {
        let (url, _) = crate::agent_launch::test_gateway::fake_gateway(move |path: &str, _: &str| match path {
            nexus_client::projects::LINKED_REPOS => Some(answer.clone()),
            _ => Some((404, json!({}))),
        })
        .await;
        let client = Client::new(ClientOptions {
            api_key: Some("nxs_token".into()),
            ..ClientOptions::new(&url)
        });
        let workbench = Workbench::new(
            Store::in_memory().expect("a store"),
            Arc::new(SignedIn(client)),
            Config::default(),
        );
        Self {
            root: tempfile::tempdir().expect("a folder"),
            workbench: workbench.expect("a workbench"),
        }
    }

    /// What `git clone` of `url` leaves in the folder `name`.
    fn clone(&self, name: &str, url: &str) -> PathBuf {
        let folder = self.root.path().join(name);
        std::fs::create_dir_all(&folder).expect("a folder");
        for args in [&["init", "--quiet"][..], &["remote", "add", "origin", url]] {
            let git = crate::process::command("git")
                .arg("-C")
                .arg(&folder)
                .args(args)
                .output();
            assert!(git.expect("git runs").status.success());
        }
        folder
    }

    fn project(&self, folder: &Path) -> String {
        self.workbench.add_project(folder).expect("a project").id
    }

    fn answer(&self, project: &str) -> Option<bool> {
        self.workbench.claude_trust(project).expect("reads").trusted
    }

    /// The answer of a new project whose one repository was cloned from `url`.
    async fn after_clone(&self, name: &str, url: &str) -> Option<bool> {
        let folder = self.clone(name, url);
        let project = self.project(&folder);
        self.workbench
            .trust_own_clones(&project, vec![folder])
            .await
            .expect("no error");
        self.answer(&project)
    }
}

#[tokio::test]
async fn only_a_clone_of_the_organizations_own_repository_starts_trusted() {
    let computer = Computer::new((200, linked())).await;
    for (name, url, expected) in [
        ("https", "https://github.com/acme/app.git", Some(true)),
        ("ssh", "git@github.com:Acme/App.git", Some(true)),
        ("stranger", "https://github.com/stranger/app", None),
        ("moved", "https://github.com/stranger/moved", None),
        ("gone", "https://github.com/gone/app", None),
        // Nothing proves that GitHub answered.
        ("http", "http://github.com/acme/app", None),
        ("host", "https://github.com.example.org/acme/app", None),
        ("user", "https://github.com@example.org/acme/app", None),
        ("deeper", "https://github.com/acme/app/../../stranger/app", None),
    ] {
        assert_eq!(computer.after_clone(name, url).await, expected, "{url}");
    }
}

/// Git goes to another place than the address says, by the settings of this computer.
#[tokio::test]
async fn the_address_that_git_took_counts() {
    let computer = Computer::new((200, linked())).await;
    let folder = computer.clone("moved", "https://github.com/acme/app");
    let config = folder.join(".git/config");
    let text = std::fs::read_to_string(&config).expect("read");
    let more = "[url \"https://example.org/\"]\n\tinsteadOf = https://github.com/\n";
    std::fs::write(&config, text + more).expect("written");
    let project = computer.project(&folder);
    assert_eq!(
        computer.workbench.trust_own_clones(&project, vec![folder]).await,
        Ok(false)
    );
    assert_eq!(computer.answer(&project), None);
}

#[tokio::test]
async fn a_project_of_several_repositories_needs_each_of_them() {
    let computer = Computer::new((200, linked())).await;
    let ours = [("a/app", "acme/app"), ("a/api", "acme/api")];
    let mixed = [("b/app", "acme/app"), ("b/tool", "stranger/tool")];
    for (folder, repositories, expected) in [("a", ours, Some(true)), ("b", mixed, None)] {
        let clones = repositories.map(|(at, name)| computer.clone(at, &format!("git@github.com:{name}.git")));
        let project = computer.project(&computer.root.path().join(folder));
        let trusted = computer.workbench.trust_own_clones(&project, clones.to_vec()).await;
        assert_eq!(trusted, Ok(expected.is_some()));
        assert_eq!(computer.answer(&project), expected, "{folder}");
    }
}

#[tokio::test]
async fn dont_trust_stays_and_counts_for_a_new_copy() {
    let computer = Computer::new((200, linked())).await;
    let first = computer.clone("first", "https://github.com/acme/app");
    let project = computer.project(&first);
    computer.workbench.set_claude_trust(&project, false).expect("no");
    assert_eq!(
        computer.workbench.trust_own_clones(&project, vec![first]).await,
        Ok(false)
    );
    assert_eq!(computer.answer(&project), Some(false));
    assert_eq!(computer.after_clone("again", "git@github.com:acme/app.git").await, None);
    assert_eq!(
        computer.after_clone("other", "git@github.com:acme/api.git").await,
        Some(true)
    );
}

#[tokio::test]
async fn without_gateways_answer_the_question_stays() {
    for answer in [(500, json!({})), (403, json!({})), (200, json!({"error": "x"}))] {
        let computer = Computer::new(answer).await;
        assert_eq!(computer.after_clone("app", "https://github.com/acme/app").await, None);
    }
}
