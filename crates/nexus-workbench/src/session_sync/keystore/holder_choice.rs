//! The person's answer, on this computer, for each device that would get their session keys from it. Before this
//! computer locks the first copy of a content key for a holder, the person sees the holder's name and code and
//! allows or refuses it ([`super::super::holder_notice`]). Until they allow it, the holder gets nothing from here.
//!
//! The answer is kept per person on a Gateway and per holder, with the keys the person saw. A holder that comes back
//! with other keys is a new holder and waits again. A holder that already holds a copy from this computer, from a
//! build before these answers, counts as allowed: its first copy is behind it.
//!
//! States: `pending` (shown, no answer), `accepted` and `refused`. A sync pass writes only `pending`, for a holder
//! it has not seen, or one whose keys changed. Only the person's answer writes `accepted` or `refused`.
use std::collections::{BTreeSet, HashMap};

use rusqlite::{OptionalExtension, TransactionBehavior, params};

use super::{FAILED, KeyStore, check};
use crate::session_sync::trust::{Holder, Keys};

pub(super) const SCHEMA: &str = "
create table if not exists sync_holder_choices (
  owner text not null,
  device_id text not null,
  encryption blob not null,
  signing blob,
  name text not null default '',
  choice text not null check (choice in ('pending', 'accepted', 'refused')),
  primary key (owner, device_id)
);
";

/// The person's answer for a holder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Shown, and not answered yet. The holder gets nothing.
    Pending,
    /// Allowed: the holder gets every key this computer holds.
    Accepted,
    /// Refused: the holder gets nothing.
    Refused,
}

impl Choice {
    fn text(self) -> &'static str {
        match self {
            Choice::Pending => "pending",
            Choice::Accepted => "accepted",
            Choice::Refused => "refused",
        }
    }

    fn parse(text: &str) -> Result<Choice, &'static str> {
        match text {
            "pending" => Ok(Choice::Pending),
            "accepted" => Ok(Choice::Accepted),
            "refused" => Ok(Choice::Refused),
            _ => Err(FAILED),
        }
    }
}

/// One recorded holder: its keys as the person saw them, Gateway's name for it, and the answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Recorded {
    pub holder: Holder,
    pub name: String,
    pub choice: Choice,
}

fn signing_blob(keys: &Keys) -> Option<Vec<u8>> {
    keys.signing.map(|key| key.to_vec())
}

fn keys_of(encryption: Vec<u8>, signing: Option<Vec<u8>>) -> Result<Keys, &'static str> {
    Ok(Keys {
        encryption: encryption.try_into().map_err(|_| FAILED)?,
        signing: signing.map(|key| key.try_into().map_err(|_| FAILED)).transpose()?,
    })
}

/// Whether a stored content key lists `id` as a holder: this computer already locked a copy for it.
fn holds_a_copy(tx: &rusqlite::Transaction<'_>, id: &str) -> Result<bool, &'static str> {
    let quoted = serde_json::to_string(id).map_err(|_| FAILED)?;
    let mut statement = check(tx.prepare("select holders from sync_keys where instr(holders, ?1) > 0"))?;
    let rows = check(statement.query_map([&quoted], |row| row.get::<_, String>(0)))?;
    for holders in rows {
        let holders: BTreeSet<String> = serde_json::from_str(&check(holders)?).map_err(|_| FAILED)?;
        if holders.contains(id) {
            return Ok(true);
        }
    }
    Ok(false)
}

impl KeyStore {
    /// The holders, of `holders`, that may get copies from this computer for `owner`: `me` and every one the person
    /// allowed with the keys listed now. A holder not seen before, or listed with other keys, is recorded as pending
    /// under Gateway's name for it (`names`), and gets nothing.
    pub(crate) fn admit(
        &self,
        owner: &str,
        me: &str,
        holders: &[Holder],
        names: &HashMap<String, String>,
    ) -> Result<BTreeSet<String>, &'static str> {
        let mut db = self.lock();
        // Read then write: immediate, so the app and the background service never interleave (see `add_holders`).
        let tx = check(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let mut admitted = BTreeSet::from([me.to_string()]);
        for holder in holders.iter().filter(|holder| holder.id != me) {
            let name = names.get(&holder.id).map(String::as_str).unwrap_or_default();
            let row: Option<(Vec<u8>, Option<Vec<u8>>, String)> = check(
                tx.query_row(
                    "select encryption, signing, choice from sync_holder_choices where owner = ?1 and device_id = ?2",
                    params![owner, holder.id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional(),
            )?;
            let choice = match row {
                Some((encryption, signing, choice)) => {
                    if keys_of(encryption, signing)? == holder.keys {
                        Choice::parse(&choice)?
                    } else {
                        // Other keys under a known id: the person's answer was for the old keys.
                        Choice::Pending
                    }
                }
                None if holds_a_copy(&tx, &holder.id)? => Choice::Accepted,
                None => Choice::Pending,
            };
            check(tx.execute(
                "insert into sync_holder_choices (owner, device_id, encryption, signing, name, choice)
                 values (?1, ?2, ?3, ?4, ?5, ?6)
                 on conflict (owner, device_id) do update set
                   encryption = ?3, signing = ?4, name = case when ?5 = '' then name else ?5 end, choice = ?6",
                params![
                    owner,
                    holder.id,
                    &holder.keys.encryption[..],
                    signing_blob(&holder.keys),
                    name,
                    choice.text()
                ],
            ))?;
            if choice == Choice::Accepted {
                admitted.insert(holder.id.clone());
            }
        }
        check(tx.commit())?;
        Ok(admitted)
    }

    /// Every holder recorded for `owner`, in id order.
    pub(crate) fn holder_choices(&self, owner: &str) -> Result<Vec<Recorded>, &'static str> {
        let db = self.lock();
        let mut statement = check(db.prepare(
            "select device_id, encryption, signing, name, choice from sync_holder_choices where owner = ?1 order by device_id",
        ))?;
        let rows = check(statement.query_map([owner], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Vec<u8>>(1)?,
                row.get::<_, Option<Vec<u8>>>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
            ))
        }))?;
        rows.map(|row| {
            let (id, encryption, signing, name, choice) = check(row)?;
            Ok(Recorded {
                holder: Holder {
                    id,
                    keys: keys_of(encryption, signing)?,
                },
                name,
                choice: Choice::parse(&choice)?,
            })
        })
        .collect()
    }

    /// Records `holder` as allowed when this computer has no answer for it yet: the person approved it here by its
    /// code. The approval is the person's latest answer, so a waiting or refused row with the same keys is allowed too.
    /// A row for other keys stays as it is: the approval was not for them.
    pub(crate) fn allow_holder(&self, owner: &str, holder: &Holder, name: &str) -> Result<(), &'static str> {
        check(self.lock().execute(
            "insert into sync_holder_choices (owner, device_id, encryption, signing, name, choice)
             values (?1, ?2, ?3, ?4, ?5, 'accepted')
             on conflict (owner, device_id) do update set choice = 'accepted'
               where sync_holder_choices.encryption = excluded.encryption
                 and sync_holder_choices.signing is excluded.signing",
            params![
                owner,
                holder.id,
                &holder.keys.encryption[..],
                signing_blob(&holder.keys),
                name
            ],
        ))?;
        Ok(())
    }

    /// Records the person's answer for `holder`, only while it is recorded with the same keys: an answer is for the
    /// keys the person saw. False when it is not.
    pub(crate) fn answer_holder(&self, owner: &str, holder: &Holder, choice: Choice) -> Result<bool, &'static str> {
        let changed = check(self.lock().execute(
            "update sync_holder_choices set choice = ?5
             where owner = ?1 and device_id = ?2 and encryption = ?3 and signing is ?4",
            params![
                owner,
                holder.id,
                &holder.keys.encryption[..],
                signing_blob(&holder.keys),
                choice.text()
            ],
        ))?;
        Ok(changed == 1)
    }
}
