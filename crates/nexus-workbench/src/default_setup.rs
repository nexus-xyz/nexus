//! The Nexus default setup script: what a project's setup runs while the project has no script of its own. It runs
//! in the project's folder, which holds every repository side by side, and installs each one's dependencies from its
//! lockfile. A missing tool or a failed install never fails it: it always exits 0.
//!
//! The Setup tab shows this text as it is, and "Write your own" starts the editor from it, so the two never differ.

/// The script, as the Setup tab shows it and the machine runs it.
pub const SCRIPT: &str = r#"#!/usr/bin/env bash
# Nexus default: runs while this project has no setup script.
# Installs each repo's dependencies from its lockfile. Never fails.
for repo in */; do
  cd "$repo" || continue
  [ -f package-lock.json ] && npm ci
  [ -f pnpm-lock.yaml ]    && pnpm install --frozen-lockfile
  [ -f yarn.lock ]         && yarn install --frozen-lockfile
  [ -f uv.lock ]           && uv sync
  [ -f Cargo.toml ]        && cargo fetch
  [ -f go.mod ]            && go mod download
  cd ..
done; exit 0
"#;

/// The Nexus default for this computer: what a new session's worktree runs when its folder is a Gateway project's own
/// copy here and has no script of its own. It runs in `/bin/sh` in the worktree, copies the repository's `.env` files
/// and installs from the lockfiles it finds. It always exits 0. Project settings › This computer shows it as it is.
pub const LOCAL_SCRIPT: &str = r#"# Nexus default for this computer: runs in each new worktree.
# Copies your .env files from the repo, then installs dependencies.
for f in "$NEXUS_PROJECT_ROOT"/.env*; do
  [ -f "$f" ] && cp -n "$f" .
done
[ -f package-lock.json ] && npm ci
[ -f pnpm-lock.yaml ]    && pnpm install --frozen-lockfile
[ -f yarn.lock ]         && yarn install --frozen-lockfile
[ -f uv.lock ]           && uv sync
exit 0
"#;

/// The variable a setup script on this computer reads for the repository its worktree came from.
pub const PROJECT_ROOT: &str = "NEXUS_PROJECT_ROOT";

/// Which setup a new worktree of a local project runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalSetup {
    /// The script saved for the project.
    Saved(String),
    /// [`LOCAL_SCRIPT`]: the folder is a Gateway project's own copy and has no script saved.
    Default,
    /// Nothing: a plain local project with no script saved.
    None,
}

impl LocalSetup {
    /// The setup for a project with `saved` (blank counts as none) whose folder is a Gateway project's own copy
    /// (`linked`). The default is never saved: "Use the Nexus default" is the same as clearing the script.
    pub fn of(saved: Option<String>, linked: bool) -> Self {
        match saved.filter(|script| !script.trim().is_empty()) {
            Some(script) => LocalSetup::Saved(script),
            None if linked => LocalSetup::Default,
            None => LocalSetup::None,
        }
    }

    /// The script that runs, if any.
    pub fn script(&self) -> Option<&str> {
        match self {
            LocalSetup::Saved(script) => Some(script),
            LocalSetup::Default => Some(LOCAL_SCRIPT),
            LocalSetup::None => None,
        }
    }

    pub fn is_default(&self) -> bool {
        matches!(self, LocalSetup::Default)
    }
}

#[cfg(test)]
mod tests {
    use super::{LOCAL_SCRIPT, LocalSetup};

    #[test]
    fn the_default_is_a_bash_script_that_never_fails() {
        assert!(super::SCRIPT.starts_with("#!/usr/bin/env bash\n"));
        assert!(super::SCRIPT.trim_end().ends_with("exit 0"));
    }

    #[test]
    fn the_local_default_is_sh_that_never_fails() {
        assert!(LOCAL_SCRIPT.starts_with("# Nexus default for this computer"));
        assert!(LOCAL_SCRIPT.trim_end().ends_with("exit 0"));
        assert!(!LOCAL_SCRIPT.contains("[["), "plain sh, no bash tests");
    }

    #[test]
    fn a_linked_folder_with_no_script_runs_the_default() {
        assert_eq!(LocalSetup::of(None, true), LocalSetup::Default);
        assert_eq!(LocalSetup::of(Some("  \n".into()), true), LocalSetup::Default);
        assert_eq!(LocalSetup::of(None, true).script(), Some(LOCAL_SCRIPT));
    }

    #[test]
    fn a_plain_folder_with_no_script_runs_nothing() {
        assert_eq!(LocalSetup::of(None, false), LocalSetup::None);
        assert_eq!(LocalSetup::of(None, false).script(), None);
    }

    #[test]
    fn a_saved_script_runs_whether_linked_or_not() {
        for linked in [true, false] {
            let setup = LocalSetup::of(Some("npm ci".into()), linked);
            assert_eq!(setup, LocalSetup::Saved("npm ci".into()));
            assert_eq!(setup.script(), Some("npm ci"));
            assert!(!setup.is_default());
        }
    }
}
