//! App action rows and their undo (`app_action_row.rs` draws them). A later row that undid a change marks that change's
//! row as undone. It shows no row of its own when the change's row is in this transcript.

use std::collections::HashMap;

use nexus_session_types::event::AppActionNotice;
use nexus_session_types::subagent::{Nest, Slot};

use crate::code_blocks::Block;

/// Where each change with an undo sits, by its token.
#[derive(Default)]
pub(super) struct AppUndos {
    rows: HashMap<String, Slot>,
}

impl AppUndos {
    /// Places `notice`'s row at `seq`, or marks the row of the change it undid. Answers the slot it placed.
    pub(super) fn place(&mut self, seq: i64, notice: AppActionNotice, blocks: &mut Nest<(i64, Block)>) -> Option<Slot> {
        let undid = notice.undoes.as_ref().and_then(|token| self.rows.get(token)).copied();
        if let Some((_, Block::AppAction { undone, .. })) = undid.and_then(|slot| blocks.get_mut(slot)) {
            *undone = true;
            return None;
        }
        let token = notice.undo.clone();
        let block = Block::AppAction {
            notice: Box::new(notice),
            undone: false,
        };
        let slot = blocks.place((seq, block), None);
        if let Some(token) = token {
            self.rows.insert(token, slot);
        }
        Some(slot)
    }
}

#[cfg(test)]
mod tests {
    use nexus_session_types::event::AppActionNotice;
    use nexus_session_types::subagent::{Flat, Nest};

    use super::AppUndos;
    use crate::code_blocks::Block;

    fn notice(action: &str, undo: Option<&str>, undoes: Option<&str>) -> AppActionNotice {
        AppActionNotice {
            action: action.into(),
            done: "archived 2 sessions".into(),
            targets: Vec::new(),
            undo: undo.map(Into::into),
            undoes: undoes.map(Into::into),
            at_ms: 1,
        }
    }

    fn undone(blocks: Nest<(i64, Block)>) -> Vec<bool> {
        blocks
            .flatten()
            .into_iter()
            .filter_map(|flat| match flat {
                Flat::Entry {
                    entry: (_, Block::AppAction { undone, .. }),
                    ..
                } => Some(undone),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn an_undo_marks_the_change_it_took_back_and_shows_no_row_of_its_own() {
        let mut undos = AppUndos::default();
        let mut blocks = Nest::default();
        undos.place(1, notice("session.archive", Some("u_1"), None), &mut blocks);
        undos.place(2, notice("session.pin", Some("u_2"), None), &mut blocks);
        let placed = undos.place(3, notice("app.undo", None, Some("u_1")), &mut blocks);
        assert_eq!(placed, None);
        assert_eq!(undone(blocks), [true, false]);
    }

    #[test]
    fn an_undo_of_a_change_not_in_this_transcript_shows_its_own_row() {
        let mut undos = AppUndos::default();
        let mut blocks = Nest::default();
        assert!(
            undos
                .place(1, notice("app.undo", None, Some("u_9")), &mut blocks)
                .is_some()
        );
        assert_eq!(undone(blocks), [false]);
    }
}
