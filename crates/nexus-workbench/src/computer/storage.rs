//! This computer's id and name, and the payer that a session keeps.
use super::{Result, Store, sql};
use rusqlite::{OptionalExtension, params};
pub(super) const SCHEMA: &str = "
create table if not exists computer_required_payers(thread_id text primary key,scope text not null,payer text not null);
create table if not exists computer_identity(id integer primary key check(id=1),computer_id text not null,name text not null);
";
impl Store {
    pub(crate) fn computer_required_payer(
        &self,
        thread: &str,
        scope: &str,
    ) -> Result<Option<crate::computer::BillingPayer>> {
        let payer: Option<String> = self
            .db
            .query_row(
                "select payer from computer_required_payers where thread_id=?1 and scope=?2",
                params![thread, scope],
                |r| r.get(0),
            )
            .optional()
            .map_err(sql)?;
        payer.map(|p| serde_json::from_str(&p).map_err(sql)).transpose()
    }
    /// This computer's id, made once and kept: its presence and its queue of local children name it.
    pub(crate) fn computer_id(&self) -> Result<String> {
        self.db
            .execute(
                "insert or ignore into computer_identity(id,computer_id,name) values(1,?1,?2)",
                params![uuid::Uuid::new_v4().to_string(), default_name()],
            )
            .map_err(sql)?;
        self.db
            .query_row("select computer_id from computer_identity where id=1", [], |r| r.get(0))
            .map_err(sql)
    }
    /// This computer's id, once the store's owner made it. A reader's store never makes it: None until then.
    pub fn made_computer_id(&self) -> Result<Option<String>> {
        self.db
            .query_row("select computer_id from computer_identity where id=1", [], |r| r.get(0))
            .optional()
            .map_err(sql)
    }
    /// This computer's id and name. Before it has an identity: no id, and its host name.
    pub(crate) fn computer_identity(&self) -> Result<(Option<String>, String)> {
        let row: Option<(String, String)> = self
            .db
            .query_row("select computer_id,name from computer_identity where id=1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
            .map_err(sql)?;
        Ok(match row {
            Some((id, name)) => (Some(id), name),
            None => (None, default_name()),
        })
    }
}
fn default_name() -> String {
    #[cfg(unix)]
    let os_name = nix::unistd::gethostname()
        .ok()
        .map(|n| n.to_string_lossy().trim_end_matches(".local").to_string());
    #[cfg(not(unix))]
    let os_name = std::env::var("COMPUTERNAME").ok();
    let mut name = os_name
        .unwrap_or_else(|| "My computer".into())
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect::<String>();
    while name.len() > 160 {
        name.pop();
    }
    if name.trim().is_empty() {
        "My computer".into()
    } else {
        name
    }
}
