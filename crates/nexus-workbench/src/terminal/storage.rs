//! Durable receipts and metadata. Raw PTY output and private input never enter this journal.
use super::*;
use crate::action_log::{TerminalAnswer, TerminalCommand};
use crate::terminal::Info;

pub(super) const SCHEMA: &str = "
create table if not exists terminal_commands (
  id text primary key,
  scope text not null,
  identity text not null,
  thread_id text not null,
  request_id text not null,
  digest text not null,
  body text not null,
  unique(scope, identity, thread_id, request_id)
);
create index if not exists terminal_commands_thread on terminal_commands(scope, identity, thread_id);
create table if not exists terminal_command_events (
  command_id text not null,
  seq integer not null,
  at integer not null,
  kind text not null,
  body text not null,
  primary key(command_id, seq)
);
";

impl Reader {
    /// The commands that agents and the person sent to session `thread`'s terminal, and what became of each, in order.
    /// None in a store from before the terminal kept them.
    pub fn terminal_commands(&self, thread: &str) -> Result<Vec<TerminalCommand>> {
        self.with(|db| {
            let kept: bool = db
                .query_row(
                    "select exists(select 1 from main.sqlite_schema where type='table' and name='terminal_commands')",
                    [],
                    |row| row.get(0),
                )
                .map_err(sql)?;
            if !kept {
                return Ok(Vec::new());
            }
            // The first event holds the command as the agent sent it. The person may have edited it since.
            let mut query = db
                .prepare(
                    "select commands.request_id, first.body, commands.body from main.terminal_commands commands
                     join main.terminal_command_events first on first.command_id = commands.id and first.seq = 1
                     where commands.thread_id = ?1 order by commands.rowid",
                )
                .map_err(sql)?;
            let rows = query
                .query_map([thread], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })
                .map_err(sql)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(sql)?;
            rows.into_iter()
                .map(|(request_id, first, last)| {
                    let first: Info = serde_json::from_str(&first).map_err(sql)?;
                    let last: Info = serde_json::from_str(&last).map_err(sql)?;
                    Ok(TerminalCommand {
                        request_id,
                        sent: first.command,
                        answer: answer(&last),
                        command: last.command,
                        shell: first.interactive,
                    })
                })
                .collect()
        })
    }
}

/// What became of a command that may have waited for the person. The status goes first: a cancelled command was never
/// started, whoever tried. `person` is written only by the app window's Run, never by an agent's call.
fn answer(info: &Info) -> TerminalAnswer {
    match (info.status.as_str(), info.decision_source.as_deref()) {
        ("awaitingUser", _) => TerminalAnswer::Waiting,
        ("declined", _) => TerminalAnswer::Declined,
        ("cancelled", _) => TerminalAnswer::Cancelled,
        ("denied", _) => TerminalAnswer::Refused,
        (_, Some("person")) => TerminalAnswer::Run,
        _ => TerminalAnswer::NotAsked,
    }
}

impl Store {
    pub(crate) fn terminal_insert(
        &self,
        scope: &str,
        identity: &str,
        thread: &str,
        key: &str,
        digest: &str,
        info: &Info,
    ) -> Result<()> {
        // A receipt and its first event commit together, before a process can start.
        let body = serde_json::to_string(&info.for_storage()).map_err(sql)?;
        let tx = self.db.unchecked_transaction().map_err(sql)?;
        // Session deletion removes receipts. A stale request can only record a receipt while its session exists.
        let inserted = tx
            .execute(
                "insert into terminal_commands (id, scope, identity, thread_id, request_id, digest, body)
             select ?1, ?2, ?3, ?4, ?5, ?6, ?7 where exists (select 1 from threads where id = ?4)",
                params![info.id, scope, identity, thread, key, digest, body],
            )
            .map_err(sql)?;
        if inserted == 0 {
            return Err("terminal_not_found: This session is no longer available.".into());
        }
        tx.execute(
            "insert into terminal_command_events (command_id, seq, at, kind, body) values (?1, 1, ?2, 'recorded', ?3)",
            params![info.id, crate::now_ms(), body],
        )
        .map_err(sql)?;
        tx.commit().map_err(sql)
    }

    pub(crate) fn terminal_save(&self, info: &Info, kind: &str) -> Result<()> {
        let body = serde_json::to_string(&info.for_storage()).map_err(sql)?;
        let tx = self.db.unchecked_transaction().map_err(sql)?;
        let changed = tx
            .execute(
                "update terminal_commands set body = ?2 where id = ?1",
                params![info.id, body],
            )
            .map_err(sql)?;
        if changed != 1 {
            return Err("terminal_history_missing: The session or command was deleted.".into());
        }
        tx.execute("insert into terminal_command_events (command_id, seq, at, kind, body) select ?1, coalesce(max(seq), 0) + 1, ?2, ?3, ?4 from terminal_command_events where command_id = ?1",
            params![info.id, crate::now_ms(), kind, body]).map_err(sql)?;
        tx.commit().map_err(sql)
    }

    pub(crate) fn terminal_receipt(
        &self,
        scope: &str,
        identity: &str,
        thread: &str,
        key: &str,
    ) -> Result<Option<(String, Info)>> {
        self.db.query_row("select digest, body from terminal_commands where scope = ?1 and identity = ?2 and thread_id = ?3 and request_id = ?4",
            params![scope, identity, thread, key], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .optional().map_err(sql)?.map(|(digest, body)| Ok((digest, serde_json::from_str(&body).map_err(sql)?))).transpose()
    }

    pub(crate) fn terminal_history(&self, scope: &str, identity: &str, thread: &str) -> Result<Vec<Info>> {
        let mut query = self.db.prepare_cached("select body from terminal_commands where scope = ?1 and identity = ?2 and thread_id = ?3 order by rowid").map_err(sql)?;
        let rows = query
            .query_map(params![scope, identity, thread], |row| row.get::<_, String>(0))
            .map_err(sql)?;
        rows.map(|row| serde_json::from_str(&row.map_err(sql)?).map_err(sql))
            .collect()
    }

    /// Shared agent shell input is an intent, not proof of a command boundary or exit.
    pub(crate) fn terminal_submission(&self, info: &Info, input: &str) -> Result<()> {
        let snapshot = info.for_storage();
        let body = serde_json::to_string(&snapshot).map_err(sql)?;
        let submitted =
            serde_json::to_string(&serde_json::json!({"terminal":snapshot,"submittedInput":input})).map_err(sql)?;
        let tx = self.db.unchecked_transaction().map_err(sql)?;
        if tx
            .execute(
                "update terminal_commands set body = ?2 where id = ?1",
                params![info.id, body],
            )
            .map_err(sql)?
            != 1
        {
            return Err("terminal_history_missing".into());
        }
        tx.execute("insert into terminal_command_events (command_id, seq, at, kind, body) select ?1, coalesce(max(seq), 0) + 1, ?2, 'shellInputSubmitted', ?3 from terminal_command_events where command_id = ?1", params![info.id, crate::now_ms(), submitted]).map_err(sql)?;
        tx.commit().map_err(sql)
    }

    pub(crate) fn terminal_submissions(&self, id: &str) -> Result<Vec<String>> {
        let mut query = self.db.prepare_cached("select json_extract(body, '$.submittedInput') from terminal_command_events where command_id = ?1 and kind = 'shellInputSubmitted' order by seq desc limit 64").map_err(sql)?;
        let mut rows = query
            .query_map([id], |row| row.get::<_, String>(0))
            .map_err(sql)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(sql)?;
        rows.reverse();
        Ok(rows)
    }

    /// At startup: commands that ran when Nexus closed end. A watched one ends `interrupted`, and is returned, so its
    /// session hears that it ended with Nexus (`terminal::watch::restart`).
    pub(crate) fn terminal_recover(&self) -> Result<Vec<crate::terminal::watch::restart::Restarted>> {
        let rows = self
            .db
            .prepare("select scope, thread_id, body from terminal_commands")
            .map_err(sql)?
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(sql)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(sql)?;
        let mut restarted = Vec::new();
        for (scope, thread, body) in rows {
            let mut info: Info = serde_json::from_str(&body).map_err(sql)?;
            let running = matches!(
                info.status.as_str(),
                "running" | "starting" | "stopping" | "providerPending"
            );
            if info.watched && !info.interactive && (running || info.nexus_closed) {
                info.status = "interrupted".into();
                info.nexus_closed = false;
                info.ended_at.get_or_insert_with(crate::now_ms);
                info.owner = "user".into();
                info.lease += 1;
                info.result_shared = false;
                self.terminal_save(&info, "recovered")?;
                restarted.push(crate::terminal::watch::restart::Restarted { scope, thread, info });
                continue;
            }
            match info.status.as_str() {
                "running" | "starting" | "stopping" | "providerPending" => info.status = "unknown".into(),
                "awaitingUser" => info.status = "cancelled".into(),
                _ => continue,
            }
            info.owner = "user".into();
            info.lease += 1;
            info.result_shared = false;
            self.terminal_save(&info, "recovered")?;
        }
        Ok(restarted)
    }
}
