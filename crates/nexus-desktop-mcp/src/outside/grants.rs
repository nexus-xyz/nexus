//! The grants of outside access: one per client the person approved, with its scope and when it was last used. The
//! file keeps a SHA-256 of each token, never the token: the client holds that. Revoking deletes the grant, so the next
//! request with its token is refused.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// What a client may do: read sessions, or read them and act on them (start, message, stop).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Read,
    Act,
}

impl Scope {
    pub fn parse(value: &str) -> Option<Scope> {
        match value {
            "read" => Some(Scope::Read),
            "act" => Some(Scope::Act),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Grant {
    pub id: String,
    /// The name the client gave. Clients name themselves, so the consent prompt says so.
    pub client: String,
    pub scope: Scope,
    /// Hex SHA-256 of the token. Never sent to the webview.
    #[serde(skip_serializing_if = "String::is_empty", default)]
    token_hash: String,
    pub created_at: i64,
    #[serde(default)]
    pub last_used_at: Option<i64>,
    /// A process of one of the app's sessions asked for it. A grant saved before this field reads as the person's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub from_session: bool,
    /// The person denied the client's calls too often in a row ([`super::confirm`]). Its token reaches nothing until
    /// the person resumes it in Settings.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suspended: bool,
    /// The program that the grant belongs to: its path, as the socket named it. Only that program's calls reach the
    /// grant ([`Grants::same_program`]). None: a grant saved before grants knew their program, or one asked for by a
    /// program the system did not name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<PathBuf>,
}

/// A grant as Settings shows it: no hash.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GrantView {
    pub id: String,
    pub client: String,
    pub scope: Scope,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
    pub suspended: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    grants: Vec<Grant>,
}

/// The grants, and the file they are saved in (none in tests).
#[derive(Debug, Default)]
pub struct Grants {
    path: Option<PathBuf>,
    grants: Vec<Grant>,
}

use nexus_workbench::orchestra::grant::sha256_hex as hash;

pub fn now_s() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
}

impl Grants {
    /// The grants saved at `path`; none when it is missing or does not read.
    pub fn load(path: PathBuf) -> Grants {
        let grants = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<File>(&bytes).ok())
            .map(|file| file.grants)
            .unwrap_or_default();
        Grants {
            path: Some(path),
            grants,
        }
    }

    pub fn views(&self) -> Vec<GrantView> {
        self.grants
            .iter()
            .map(|grant| GrantView {
                id: grant.id.clone(),
                client: grant.client.clone(),
                scope: grant.scope,
                created_at: grant.created_at,
                last_used_at: grant.last_used_at,
                suspended: grant.suspended,
            })
            .collect()
    }

    /// Whether `client`'s grant is suspended.
    pub fn is_suspended(&self, client: &str) -> bool {
        self.grants
            .iter()
            .any(|grant| grant.client == client && grant.suspended)
    }

    /// Suspends `client`'s grant. False: it has none, or it is suspended already.
    pub fn suspend(&mut self, client: &str) -> Result<bool, String> {
        let Some(grant) = self
            .grants
            .iter_mut()
            .find(|grant| grant.client == client && !grant.suspended)
        else {
            return Ok(false);
        };
        grant.suspended = true;
        self.save()?;
        Ok(true)
    }

    /// The person resumes grant `id` in Settings. The answer is its client's name; None: no such suspended grant.
    pub fn resume(&mut self, id: &str) -> Result<Option<String>, String> {
        let Some(grant) = self.grants.iter_mut().find(|grant| grant.id == id && grant.suspended) else {
            return Ok(None);
        };
        grant.suspended = false;
        let client = grant.client.clone();
        self.save()?;
        Ok(Some(client))
    }

    /// A new grant for `client`, asked for by one of the person's own processes ([`Grants::add_as`]).
    pub fn add(&mut self, client: &str, scope: Scope) -> Result<String, String> {
        self.add_as(client, scope, false, None)
    }

    /// A new grant for `client` with a new token, which only the caller sees. It replaces the earlier grant of the same
    /// name and the same kind of caller (`from_session`: a process of one of the app's sessions, or not), so a new
    /// approval, such as read to act, leaves no old token. A session's request never replaces the person's grant, nor
    /// the person's a session's. `program`: the path of the program that asked; only it may use the grant.
    pub fn add_as(
        &mut self,
        client: &str,
        scope: Scope,
        from_session: bool,
        program: Option<PathBuf>,
    ) -> Result<String, String> {
        let token = nexus_workbench::orchestra::grant::new_token();
        self.grants
            .retain(|grant| grant.client != client || grant.from_session != from_session);
        self.grants.push(Grant {
            id: uuid::Uuid::new_v4().simple().to_string(),
            client: client.into(),
            scope,
            token_hash: hash(&token),
            created_at: now_s(),
            last_used_at: None,
            from_session,
            suspended: false,
            program,
        });
        self.save()?;
        Ok(token)
    }

    /// Whether `program` may use grant `id`: true for the program the grant belongs to. A grant that has none yet
    /// (saved before grants knew their program) takes the first program the system names, and keeps it. `program`
    /// None, the system did not name it: true only for a grant that has none.
    pub fn same_program(&mut self, id: &str, program: Option<&Path>) -> bool {
        let Some(grant) = self.grants.iter_mut().find(|grant| grant.id == id) else {
            return false;
        };
        match (&grant.program, program) {
            (Some(bound), Some(program)) => bound == program,
            (Some(_), None) => false,
            (None, None) => true,
            (None, Some(program)) => {
                grant.program = Some(program.to_path_buf());
                // Saving can fail; the binding holds in memory until the app quits.
                let _ = self.save();
                true
            }
        }
    }

    pub fn revoke(&mut self, id: &str) -> Result<bool, String> {
        let before = self.grants.len();
        self.grants.retain(|grant| grant.id != id);
        if self.grants.len() == before {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    /// The grant that holds `token`, marked used now. None: no token, or a revoked or unknown one.
    pub fn authorize(&mut self, token: &str) -> Option<Grant> {
        if token.is_empty() {
            return None;
        }
        let wanted = hash(token);
        let grant = self
            .grants
            .iter_mut()
            .find(|grant| nexus_workbench::orchestra::grant::same_token(&grant.token_hash, &wanted))?;
        let now = now_s();
        // Saved at most once a minute: last use is for the person's eyes, not an audit log.
        let stale = grant.last_used_at.is_none_or(|at| now - at >= 60);
        grant.last_used_at = Some(now);
        let found = grant.clone();
        if stale {
            let _ = self.save();
        }
        Some(found)
    }

    /// Writes the file private to the person (0600), through a temporary file and a rename.
    fn save(&self) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let bytes = serde_json::to_vec_pretty(&File {
            grants: self.grants.clone(),
        })
        .map_err(|error| error.to_string())?;
        write_private(path, &bytes).map_err(|error| format!("Could not save outside access: {error}"))
    }
}

pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    nexus_desktop_core::atomic_file::write_atomic_closed(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_reaches_its_grant_until_it_is_revoked() {
        let mut grants = Grants::default();
        let token = grants.add("Claude Code", Scope::Read).expect("add");
        assert!(grants.authorize("").is_none());
        assert!(grants.authorize("wrong").is_none());
        let grant = grants.authorize(&token).expect("granted");
        assert_eq!((grant.client.as_str(), grant.scope), ("Claude Code", Scope::Read));
        assert!(grant.last_used_at.is_some());
        assert!(grants.revoke(&grant.id).expect("revoke"));
        assert!(grants.authorize(&token).is_none());
    }

    #[test]
    fn a_read_to_act_upgrade_replaces_the_earlier_grant() {
        let mut grants = Grants::default();
        let first = grants.add("nexus CLI", Scope::Read).expect("add");
        let second = grants.add("nexus CLI", Scope::Act).expect("add");
        assert!(grants.authorize(&first).is_none());
        assert_eq!(grants.authorize(&second).map(|grant| grant.scope), Some(Scope::Act));
        assert_eq!(grants.views().len(), 1);
    }

    /// The same name from the other kind of caller never replaces a grant, either way.
    #[test]
    fn a_session_and_the_person_never_replace_each_others_grant() {
        let mut grants = Grants::default();
        let persons = grants.add_as("script", Scope::Act, false, None).expect("add");
        let sessions = grants.add_as("script", Scope::Read, true, None).expect("add");
        assert!(grants.authorize(&persons).is_some());
        let again = grants.add_as("script", Scope::Read, false, None).expect("add");
        assert!(grants.authorize(&persons).is_none());
        assert!(grants.authorize(&sessions).is_some_and(|grant| grant.from_session));
        assert!(grants.authorize(&again).is_some_and(|grant| !grant.from_session));
        assert_eq!(grants.views().len(), 2);
    }

    /// A file saved before grants knew their caller still loads, and its grants are the person's.
    #[test]
    fn a_grant_saved_without_its_caller_loads_as_the_persons() {
        let dir = std::env::temp_dir().join(format!("nexus-outside-grants-old-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("outside-access.json");
        let token = "old-token";
        let old = format!(
            r#"{{"grants":[{{"id":"g1","client":"nexus CLI","scope":"act","tokenHash":"{}","createdAt":1}}]}}"#,
            hash(token)
        );
        std::fs::write(&path, old).expect("write");
        let mut grants = Grants::load(path.clone());
        let grant = grants.authorize(token).expect("loaded");
        assert!(!grant.from_session);
        grants.add_as("nexus CLI", Scope::Act, true, None).expect("add");
        assert!(
            grants.authorize(token).is_some(),
            "a session's grant leaves the person's"
        );
        // It has no program yet: the first program named takes it, and the file keeps that.
        assert!(grants.same_program("g1", Some(Path::new("/usr/local/bin/nexus"))));
        let mut again = Grants::load(path);
        assert!(!again.same_program("g1", Some(Path::new("/tmp/other"))));
        assert!(again.same_program("g1", Some(Path::new("/usr/local/bin/nexus"))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A grant reaches only the program that asked for it, and never a program the system did not name.
    #[test]
    fn a_grant_belongs_to_the_program_that_asked_for_it() {
        let mut grants = Grants::default();
        let nexus = Path::new("/usr/local/bin/nexus");
        let token = grants
            .add_as("nexus CLI", Scope::Act, false, Some(nexus.to_path_buf()))
            .expect("add");
        let id = grants.authorize(&token).expect("granted").id;
        assert!(grants.same_program(&id, Some(nexus)));
        assert!(!grants.same_program(&id, Some(Path::new("/usr/bin/python3"))));
        assert!(!grants.same_program(&id, None));
        assert!(!grants.same_program("nope", Some(nexus)));
    }

    /// A suspended grant stays suspended in the file until the person resumes it.
    #[test]
    fn a_suspension_is_saved_until_the_person_resumes_it() {
        let dir = std::env::temp_dir().join(format!("nexus-outside-suspend-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("outside-access.json");
        let mut grants = Grants::load(path.clone());
        grants.add("nexus CLI", Scope::Act).expect("add");
        assert!(!grants.is_suspended("nexus CLI"));
        assert_eq!(grants.suspend("nexus CLI"), Ok(true));
        assert_eq!(grants.suspend("nexus CLI"), Ok(false));
        assert_eq!(grants.suspend("nobody"), Ok(false));
        let mut again = Grants::load(path);
        assert!(again.is_suspended("nexus CLI"));
        let id = again.views()[0].id.clone();
        assert_eq!(again.resume(&id), Ok(Some("nexus CLI".into())));
        assert_eq!(again.resume(&id), Ok(None));
        assert!(!again.is_suspended("nexus CLI"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_file_is_private_and_holds_no_token() {
        let dir = std::env::temp_dir().join(format!("nexus-outside-grants-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("outside-access.json");
        let mut grants = Grants::load(path.clone());
        let token = grants.add("script", Scope::Act).expect("add");
        let text = std::fs::read_to_string(&path).expect("saved");
        assert!(!text.contains(&token));
        assert!(text.contains(&hash(&token)));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).expect("metadata").permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let mut again = Grants::load(path);
        assert!(again.authorize(&token).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
