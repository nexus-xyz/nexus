//! "Your phone wants to use this computer": the person's phones that asked to turn Remote control on here, per account
//! (`device_link::turn_on`). Only a phone's verified ask writes a row. No row turns Remote control on: only the person's
//! answer here does.

use rusqlite::{OptionalExtension, params};

use super::{Result, Store, sql};
use crate::session_sync::Identity;

pub(super) const SCHEMA: &str = "
create table if not exists remote_control_turn_on_asks (
  scope text not null, owner text not null, device_id text not null,
  shown_at integer not null, quiet_until integer,
  primary key(scope,owner,device_id)
);
";

/// The person sees one phone's ask at most once in this long, and the question stays this long.
pub const ASK_AGAIN_MS: i64 = 10 * 60 * 1000;
/// After "Not now", the same phone's asks show nothing for this long.
pub const DISMISS_QUIET_MS: i64 = 60 * 60 * 1000;

/// A phone whose ask the person sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnOnAsk {
    pub device_id: String,
    pub shown_at: i64,
}

/// A device removed here asks nothing.
const NOT_REMOVED: &str = "not exists (select 1 from code_control_revoked_devices r
                             where r.scope=?1 and r.owner=?2 and r.device_id=?3)";

impl Store {
    /// Keeps that `device_id` asked at `now`. True when the person sees its ask: shown now, or still shown from an ask
    /// less than [`ASK_AGAIN_MS`] ago. False while the person put this phone off, or after it was removed here.
    pub(crate) fn turn_on_ask(&self, identity: &Identity, device_id: &str, now: i64) -> Result<bool> {
        let tx = self.db.unchecked_transaction().map_err(sql)?;
        let allowed: bool = tx
            .query_row(
                &format!("select {NOT_REMOVED}"),
                params![identity.scope, identity.user, device_id],
                |row| row.get(0),
            )
            .map_err(sql)?;
        if !allowed {
            return Ok(false);
        }
        let row: Option<(i64, Option<i64>)> = tx
            .query_row(
                "select shown_at,quiet_until from remote_control_turn_on_asks
                 where scope=?1 and owner=?2 and device_id=?3",
                params![identity.scope, identity.user, device_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(sql)?;
        match row {
            Some((_, Some(quiet))) if quiet > now => return Ok(false),
            Some((shown, None)) if now.saturating_sub(shown) < ASK_AGAIN_MS => return Ok(true),
            _ => {}
        }
        tx.execute(
            "insert into remote_control_turn_on_asks(scope,owner,device_id,shown_at,quiet_until) values(?1,?2,?3,?4,null)
             on conflict(scope,owner,device_id) do update set shown_at=excluded.shown_at, quiet_until=null",
            params![identity.scope, identity.user, device_id, now],
        )
        .map_err(sql)?;
        tx.commit().map_err(sql)?;
        Ok(true)
    }

    /// The asks the person sees at `now`, the newest first: each shown less than [`ASK_AGAIN_MS`] ago, not put off, and
    /// from a device not removed here.
    pub(crate) fn turn_on_asks(&self, identity: &Identity, now: i64) -> Result<Vec<TurnOnAsk>> {
        let mut query = self
            .db
            .prepare(
                "select a.device_id,a.shown_at from remote_control_turn_on_asks a
                 where a.scope=?1 and a.owner=?2 and a.shown_at>?3 and a.quiet_until is null
                   and not exists (select 1 from code_control_revoked_devices r
                                   where r.scope=a.scope and r.owner=a.owner and r.device_id=a.device_id)
                 order by a.shown_at desc",
            )
            .map_err(sql)?;
        let rows = query
            .query_map(
                params![identity.scope, identity.user, now.saturating_sub(ASK_AGAIN_MS)],
                |row| {
                    Ok(TurnOnAsk {
                        device_id: row.get(0)?,
                        shown_at: row.get(1)?,
                    })
                },
            )
            .map_err(sql)?;
        rows.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    /// "Not now": the phone's asks show nothing for [`DISMISS_QUIET_MS`] from `now`.
    pub(crate) fn turn_on_dismiss(&self, identity: &Identity, device_id: &str, now: i64) -> Result<()> {
        self.db
            .execute(
                "update remote_control_turn_on_asks set quiet_until=?4 where scope=?1 and owner=?2 and device_id=?3",
                params![
                    identity.scope,
                    identity.user,
                    device_id,
                    now.saturating_add(DISMISS_QUIET_MS)
                ],
            )
            .map(|_| ())
            .map_err(sql)
    }

    /// Remote control is on: every ask is answered, and none shows again when it is off later.
    pub(crate) fn turn_on_asks_clear(&self, identity: &Identity) -> Result<()> {
        self.db
            .execute(
                "delete from remote_control_turn_on_asks where scope=?1 and owner=?2",
                params![identity.scope, identity.user],
            )
            .map(|_| ())
            .map_err(sql)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn me() -> Identity {
        Identity {
            scope: "gw|org".into(),
            user: "person-a".into(),
        }
    }

    fn shown(store: &Store, now: i64) -> Vec<String> {
        let asks = store.turn_on_asks(&me(), now).expect("asks");
        asks.into_iter().map(|ask| ask.device_id).collect()
    }

    /// A phone's ask shows at most once in ten minutes, "Not now" quiets it for an hour, and a phone removed here asks
    /// nothing.
    #[test]
    fn a_phone_asks_at_most_once_in_ten_minutes_and_not_now_quiets_it_for_an_hour() {
        let store = Store::in_memory().expect("store");
        let t = 1_800_000_000_000;
        assert!(store.turn_on_ask(&me(), "dev_phone", t).expect("ask"));
        assert_eq!(shown(&store, t), ["dev_phone"]);
        // Again within ten minutes: still shown from the first ask, and not shown anew.
        assert!(store.turn_on_ask(&me(), "dev_phone", t + 60_000).expect("ask"));
        let asks = store.turn_on_asks(&me(), t + 60_000).expect("asks");
        assert_eq!(asks[0].shown_at, t, "the first ask stands");
        assert!(
            shown(&store, t + ASK_AGAIN_MS).is_empty(),
            "the question goes after ten minutes"
        );
        assert!(store.turn_on_ask(&me(), "dev_phone", t + ASK_AGAIN_MS).expect("ask"));
        assert_eq!(shown(&store, t + ASK_AGAIN_MS), ["dev_phone"], "shown again");

        let later = t + ASK_AGAIN_MS + 1000;
        store.turn_on_dismiss(&me(), "dev_phone", later).expect("not now");
        assert!(shown(&store, later).is_empty());
        assert!(
            !store
                .turn_on_ask(&me(), "dev_phone", later + ASK_AGAIN_MS * 2)
                .expect("ask"),
            "quiet"
        );
        assert!(
            store
                .turn_on_ask(&me(), "dev_phone", later + DISMISS_QUIET_MS)
                .expect("ask"),
            "an hour on"
        );

        store.control_revoke(&me(), "dev_old").expect("removed");
        assert!(!store.turn_on_ask(&me(), "dev_old", later).expect("ask"));
        assert!(!shown(&store, later + DISMISS_QUIET_MS).contains(&"dev_old".to_string()));

        store.turn_on_asks_clear(&me()).expect("clear");
        assert!(shown(&store, later + DISMISS_QUIET_MS).is_empty());
    }
}
