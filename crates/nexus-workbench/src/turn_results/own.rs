//! `getTurn` for a session on an agent of the person's own.

use nexus_protocol::args::GetTurnArgs;
use nexus_protocol::hello::Limits;
use nexus_protocol::turns::{Turn, TurnState};

use super::{TurnError, bare, started, until_final};
use crate::Workbench;
use crate::local_acp::History;

impl History<'_> {
    /// As [`Workbench::turn`]. Such a session keeps its waiting messages in its process alone, so a message that still
    /// waited when the process ended has no turn.
    pub async fn turn(&self, args: &GetTurnArgs, limits: &Limits) -> Result<Turn, TurnError> {
        let moved = self.0.local_acp_history_changes();
        let (workbench, asked) = (self.0.clone(), args.clone());
        until_final(args, limits, moved, move |units| read(&workbench, &asked, units)).await
    }
}

fn read(workbench: &Workbench, args: &GetTurnArgs, units: u32) -> Result<Turn, TurnError> {
    workbench.custom_acp_history().with_owner(|store, _, scope| {
        let log = store.custom_log(&scope, &args.session)?;
        if let Some(start) = log.turn_start(&args.turn)? {
            return Ok(started(&log, &args.turn, start, args.offset.unwrap_or(0), units));
        }
        // A message leaves the line under the store's lock, with its `TurnStart`.
        let process = workbench.inner.custom_processes.of(&args.session);
        Ok(match process.is_some_and(|process| process.waits(&args.turn)) {
            true => Ok(bare(&args.turn, TurnState::Queued)),
            false => Err(TurnError::NotFound),
        })
    })?
}
