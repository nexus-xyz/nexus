use rusqlite::{OptionalExtension, params};

use super::{Reader, Store, sql};
use crate::Result;

pub(crate) struct LinkedReport {
    pub id: i64,
    pub after_seq: i64,
    pub text: String,
}

impl Reader {
    /// A parent message that reached the child by this turn end and still belongs to its conversation.
    pub(crate) fn has_parent_message(&self, child: &str, parent: &str, after: i64, end: i64) -> Result<bool> {
        self.with(|db| {
            db.prepare_cached(
                "select exists (
                    select 1 from events m where m.thread_id = ?1 and m.seq > ?3 and m.seq < ?4
                      and json_extract(m.body, '$.kind') = 'user'
                      and json_extract(m.body, '$.from.kind') = 'session'
                      and json_extract(m.body, '$.from.threadId') = ?2
                      and not exists (
                          select 1 from events e where e.thread_id = m.thread_id and e.seq > m.seq
                            and case json_extract(e.body, '$.kind')
                              when 'queueCancel' then json_extract(e.body, '$.seq') = m.seq
                              when 'revert' then json_extract(e.body, '$.turn') < m.seq
                              when 'rewind' then json_extract(e.body, '$.before') <= m.seq
                            end
                      )
                )",
            )
            .map_err(sql)?
            .query_row(params![child, parent, after, end], |row| row.get(0))
            .map_err(sql)
        })
    }

    /// The last receipt a rewind took out of the parent's conversation.
    pub(crate) fn rewound_result(&self, child: &str) -> Result<Option<i64>> {
        self.with(|db| {
            db.prepare_cached("select seq from rewound_linked_results where thread_id = ?1")
                .map_err(sql)?
                .query_row([child], |row| row.get(0))
                .optional()
                .map_err(sql)
        })
    }

    pub(crate) fn linked_reports(&self, child: &str) -> Result<Vec<LinkedReport>> {
        self.with(|db| {
            let mut query = db
                .prepare_cached("select id, after_seq, text from linked_reports where thread_id = ?1 order by id")
                .map_err(sql)?;
            let rows = query
                .query_map([child], |row| {
                    Ok(LinkedReport {
                        id: row.get(0)?,
                        after_seq: row.get(1)?,
                        text: row.get(2)?,
                    })
                })
                .map_err(sql)?;
            rows.collect::<rusqlite::Result<_>>().map_err(sql)
        })
    }

    pub(crate) fn linked_report_parents(&self) -> Result<Vec<String>> {
        self.with(|db| {
            let mut query = db
                .prepare_cached(
                    "select distinct t.parent_thread_id from linked_reports r
                 join threads t on t.id = r.thread_id where t.parent_thread_id is not null",
                )
                .map_err(sql)?;
            let rows = query.query_map([], |row| row.get(0)).map_err(sql)?;
            rows.collect::<rusqlite::Result<_>>().map_err(sql)
        })
    }

    pub(crate) fn has_linked_report(&self, child: &str, id: Option<i64>) -> Result<bool> {
        self.with(|db| {
            db.prepare_cached(
                "select exists (
                    select 1 from linked_reports where thread_id = ?1 and (?2 is null or id = ?2)
                )",
            )
            .map_err(sql)?
            .query_row(params![child, id], |row| row.get(0))
            .map_err(sql)
        })
    }
}

impl Store {
    pub(crate) fn add_linked_report(&self, child: &str, parent: &str, text: &str) -> Result<bool> {
        let rows = self
            .db
            .execute(
                "insert into linked_reports (thread_id, after_seq, text)
             select id, coalesce((select max(seq) from events where thread_id = ?1), 0), ?3
             from threads where id = ?1 and parent_thread_id = ?2",
                params![child, parent, text],
            )
            .map_err(sql)?;
        Ok(rows != 0)
    }

    pub(crate) fn confirm_linked_report(&self, child: &str, id: i64) -> Result<()> {
        self.db
            .execute(
                "delete from linked_reports where thread_id = ?1 and id = ?2",
                params![child, id],
            )
            .map_err(sql)?;
        Ok(())
    }
}
