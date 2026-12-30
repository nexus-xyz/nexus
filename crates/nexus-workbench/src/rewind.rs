//! Rewind the conversation before a person's message, without the files or together with them (`files_back.rs`).
//! Exact turn boundaries keep the provider's native context. Other boundaries start from the retained transcript.
//! This also works before the first turn, between messages in one turn, and without a repository.

use std::borrow::Cow;

use crate::driver::Out;
use crate::event::{SessionAgent, StoredEvent, ThreadStatus, WbEvent};
use crate::files_back::{self, FilesBack, NotBack};
use crate::store::ThreadRecord;
use crate::{
    Emit, Gated, Live, Result, Reverting, Rewind, StopReason, Turn, TurnPhase, Workbench, checkpoint_prefix,
    conversation, copied_until, git, now_ms, reverted_spans,
};

/// The saved text still owed to this conversation.
pub(super) struct PendingSeed {
    text: String,
    pub(super) prompted: bool,
}

impl PendingSeed {
    pub(super) fn new(text: String) -> Self {
        Self { text, prompted: false }
    }

    pub(super) fn prepend(&mut self, prompt: &mut String) {
        prompt.insert_str(0, &self.text);
        self.prompted = true;
    }
}

pub(super) fn seeded_prompt<'a>(seed: Option<&str>, prompt: &'a str) -> Cow<'a, str> {
    match seed {
        Some(seed) => Cow::Owned(format!("{seed}{prompt}")),
        None => Cow::Borrowed(prompt),
    }
}

/// Opening a native session and echoing input do not show that its agent read the prompt.
pub(super) fn answers_seed(out: &Out) -> bool {
    match out {
        Out::Delta { text, parent: None, .. }
        | Out::Event(WbEvent::Text { text, parent: None, .. } | WbEvent::Thinking { text, parent: None, .. }) => {
            !text.is_empty()
        }
        Out::Event(WbEvent::Tool { parent: None, .. }) => true,
        _ => false,
    }
}

impl Workbench {
    pub(super) fn confirm_seed(&self, thread_id: &str, live: &Live, finished: Option<&Turn>) {
        let seed = {
            let mut state = live.state();
            let seed_prompt = finished
                .or_else(|| state.turns.front())
                .is_some_and(|turn| turn.seed_prompt && turn.phase != TurnPhase::Waiting);
            if !seed_prompt || !state.initialized || !state.seed.as_ref().is_some_and(|seed| seed.prompted) {
                return;
            }
            state.seed.take()
        };
        if let Some(seed) = seed
            && let Err(error) = self.store().clear_answered_seed(thread_id, &seed.text)
        {
            eprintln!("nexus-workbench: {thread_id}: could not retire the saved transcript: {error}");
        }
    }

    /// A refused native rewind must never send another prompt into the discarded conversation.
    pub(crate) fn restart_rewound_conversation(
        &self,
        record: &mut ThreadRecord,
        events: &[StoredEvent],
        sending: i64,
    ) -> Result<()> {
        let files = events.iter().rev().find_map(|stored| match stored.event {
            WbEvent::Rewind { files, .. } => Some(files),
            _ => None,
        });
        self.restart_conversation(record, events, sending, rewound(files.flatten()))
    }

    /// A revert before the agent answered its saved text: the next prompt carries only what the revert kept.
    pub(crate) fn reseed_after_revert(&self, thread_id: &str, files: u32) -> Result<()> {
        let store = self.store();
        let mut record = store.thread(thread_id)?.ok_or("This session no longer exists.")?;
        if record.seed.is_none() {
            return Ok(());
        }
        let events = store.events_after(thread_id, 0)?;
        drop(store);
        let sending = events.last().map_or(1, |event| event.seq + 1);
        self.restart_conversation(&mut record, &events, sending, rewound(Some(files)))
    }

    /// Starts a new native conversation for the message numbered `sending`, told first what was said before it, after
    /// `lead` (why it starts again).
    pub(crate) fn restart_conversation(
        &self,
        record: &mut ThreadRecord,
        events: &[StoredEvent],
        sending: i64,
        lead: &str,
    ) -> Result<()> {
        record.native_id = uuid::Uuid::new_v4().to_string();
        record.native_started = false;
        record.fork_from = None;
        record.seed = transcript(&copied_until(events, sending - 1), lead);
        record.summary.context_tokens = None;
        record.summary.context_window = None;
        record.summary.updated_at = now_ms();
        // An empty cut records the native reset without dimming the replacement prompt already logged by send.
        let before = events.last().map_or(1, |event| event.seq + 1);
        let event = self.store().save_thread_with_event(
            record,
            &WbEvent::Rewind {
                before,
                cursor: None,
                files: None,
            },
        )?;
        if self.emits_scope(&record.scope) {
            self.inner.host.emit(Emit::Event(event));
        }
        Ok(())
    }

    pub async fn rewind_message(&self, thread_id: &str, seq: i64) -> Result<()> {
        // Hold through validation, stopping the idle process, and the atomic write. Sends cannot race the cut.
        let _reverting = self
            .rests_when(thread_id, || self.can_rewind_message(thread_id, seq))
            .await?;
        self.cut_before(thread_id, seq, None)?;
        Ok(())
    }

    /// [`Workbench::rewind_message`] that also puts the files back as they were when the turn ending at event `turn`
    /// ended, the last one before the message. Both happen, or neither, or the error says which files are left changed.
    /// A new file goes only when the session's log shows that the agent made it, and the others are in the answer.
    pub async fn rewind_with_files(
        &self,
        thread_id: &str,
        seq: i64,
        turn: i64,
    ) -> std::result::Result<FilesBack, NotBack> {
        let _reverting = self
            .rests_when(thread_id, || {
                self.can_rewind_message(thread_id, seq)?;
                self.is_last_turn_before(thread_id, seq, turn)
            })
            .await?;
        let plan = self.plan_back(thread_id, turn)?;
        let run = nexus_task::spawn_blocking(move || -> std::result::Result<_, NotBack> {
            let (going, back) = FilesBack::read(&plan)?;
            if !going.steps.is_empty() {
                plan.keep_copy(&going.now)?;
            }
            Ok((files_back::swap(&plan.dir, &plan.target, &going.steps)?, back))
        });
        let (swapped, back) = run.await.map_err(|error| error.to_string())??;
        let cut = match self.cut_before(thread_id, seq, Some(back.files)) {
            Ok(cut) => cut,
            Err(reason) => {
                let undone = nexus_task::spawn_blocking(move || swapped.undo(reason)).await;
                return Err(undone.map_err(|error| error.to_string())?);
            }
        };
        // As after a revert: the next turn's changes are counted from the folder as it is now.
        let folder = self.record(thread_id).ok().and_then(|record| self.workdir(&record));
        let refname = format!("{}{cut:010}r", checkpoint_prefix(thread_id));
        let tidied = nexus_task::spawn_blocking(move || {
            swapped.keep();
            folder.map_or(Ok(()), |dir| git::checkpoint(&dir, &refname))
        });
        if let Err(error) = tidied.await.map_err(|error| error.to_string()).and_then(|done| done) {
            eprintln!("nexus-workbench: {thread_id}: {error}");
        }
        Ok(back)
    }

    /// What [`Workbench::rewind_with_files`] would do, for the person to confirm. Nothing changes.
    pub async fn rewind_with_files_preview(&self, thread_id: &str, seq: i64, turn: i64) -> Result<FilesBack> {
        self.checkpoint_written(thread_id).await;
        self.can_rewind_message(thread_id, seq)?;
        self.is_last_turn_before(thread_id, seq, turn)?;
        let plan = self.plan_back(thread_id, turn)?;
        let (_, back) = nexus_task::spawn_blocking(move || FilesBack::read(&plan))
            .await
            .map_err(|error| error.to_string())??;
        Ok(back)
    }

    /// Stops the idle agent of a session that `can` go back. A refusal leaves the agent as it is. No message reaches the
    /// session until the answer drops.
    async fn rests_when(&self, thread_id: &str, can: impl Fn() -> Result<()>) -> Result<Gated> {
        let reverting = Reverting::hold(self, thread_id)?;
        // A subsession whose turn just ended holds the rewind until what its branch changed is measured.
        self.children_measured(thread_id).await;
        can()?;
        if let Some(live) = self.live(thread_id) {
            self.stop_live(&live, StopReason::Stop, None);
        }
        self.settle(thread_id).await?;
        self.checkpoint_written(thread_id).await;
        can()?;
        Ok(reverting)
    }

    /// Writes the cut before the message `seq`, and answers the cut's own seq. `files`: how many went back with it.
    fn cut_before(&self, thread_id: &str, seq: i64, files: Option<u32>) -> Result<i64> {
        let store = self.store();
        let mut record = store.thread(thread_id)?.ok_or("This session no longer exists.")?;
        let all = store.events_after(thread_id, 0)?;
        let cursor = record
            .native_started
            .then(|| native_cursor(&all, seq, record.summary.agent))
            .flatten();
        if cursor.is_none() {
            record.native_id = uuid::Uuid::new_v4().to_string();
            record.native_started = false;
            record.fork_from = None;
            record.seed = transcript(&copied_until(&all, seq - 1), rewound(files));
        }
        record.summary.status = ThreadStatus::Idle;
        record.summary.context_tokens = None;
        record.summary.context_window = None;
        record.summary.updated_at = now_ms();
        store.disarm_result_resume(thread_id)?;
        let cut = WbEvent::Rewind {
            before: seq,
            cursor,
            files,
        };
        let event = store.save_thread_with_event(&record, &cut)?;
        let cut = event.seq;
        if self.emits_scope(&record.scope) {
            self.inner.host.emit(Emit::Event(event));
            self.inner.host.emit(Emit::Thread(Box::new(record.summary)));
        }
        drop(store);
        if let Err(error) = self.reset_cursors(thread_id) {
            eprintln!("nexus-workbench: {thread_id}: {error}");
        }
        Ok(cut)
    }

    fn is_last_turn_before(&self, thread_id: &str, seq: i64, turn: i64) -> Result<()> {
        let events = self.reader().events_after(thread_id, 0)?;
        let (kept, _) = conversation(&events, self.record(thread_id)?.summary.agent);
        match kept.iter().rfind(|(end, _)| *end < seq) {
            Some((end, _)) if *end == turn => Ok(()),
            _ => Err("That is not the last turn that ended before this message.".into()),
        }
    }

    fn can_rewind_message(&self, thread_id: &str, seq: i64) -> Result<()> {
        let record = self.record(thread_id)?;
        if !self.emits_scope(&record.scope) {
            return Err("That session is not in this organization.".into());
        }
        let live_busy = self.live(thread_id).is_some_and(|live| {
            let state = live.state();
            !state.turns.is_empty() || !state.background.is_empty()
        });
        if record.summary.status.busy() || live_busy {
            return Err("Stop the agent and its background work before rewinding this conversation.".into());
        }
        self.refuse_revert_with_crew(thread_id)?;
        self.refuse_revert_with_kept(thread_id)?;
        let events = self.reader().events_after(thread_id, 0)?;
        let undone = reverted_spans(&events);
        if !events.iter().any(|stored| {
            stored.seq == seq
                && matches!(stored.event, WbEvent::User { from: None, .. })
                && !undone.iter().any(|(after, end)| *after < seq && seq < *end)
        }) {
            return Err("This message is no longer part of the conversation.".into());
        }
        Ok(())
    }
}

/// Native APIs rewind whole turns. Use them only when that cannot remove a message before the selected one.
fn native_cursor(events: &[StoredEvent], before: i64, agent: SessionAgent) -> Option<String> {
    let spans = reverted_spans(events);
    let kept = |stored: &&StoredEvent| {
        !spans
            .iter()
            .any(|(after, end)| *after < stored.seq && stored.seq < *end)
    };
    let prior: Vec<_> = events
        .iter()
        .filter(|stored| stored.seq < before)
        .filter(kept)
        .collect();
    let turn = prior
        .iter()
        .rfind(|stored| matches!(stored.event, WbEvent::TurnEnd { .. }))?
        .seq;
    if prior.iter().any(|stored| {
        stored.seq > turn
            && matches!(
                stored.event,
                WbEvent::User { .. } | WbEvent::TurnStart { .. } | WbEvent::Text { .. } | WbEvent::Tool { .. }
            )
    }) {
        return None;
    }
    let mut cut = events.to_vec();
    cut.push(StoredEvent {
        thread_id: String::new(),
        seq: events.last()?.seq + 1,
        at: 0,
        event: WbEvent::Revert { turn, files: 0 },
    });
    match conversation(&cut, agent).1 {
        Some(Rewind::At(cursor)) => Some(cursor),
        _ => None,
    }
}

/// Why a rewound conversation starts again. `files`: how many went back with it. Without it, they stay as they are now.
fn rewound(files: Option<u32>) -> &'static str {
    match files {
        None => {
            "The person rewound this conversation. Continue from the saved transcript below. \
             Files have not been restored; inspect them before relying on earlier file state."
        }
        Some(_) => {
            "The person rewound this conversation, and put the files back as they were when an earlier turn ended. \
             Some new files can still be there. \
             Continue from the saved transcript below. Inspect the files before relying on what it says of them."
        }
    }
}

/// Keep the full saved text, including queue edits, rather than silently clipping an earlier part of the conversation.
/// `lead` says why the conversation starts again.
fn transcript(events: &[StoredEvent], lead: &str) -> Option<String> {
    let mut edits = std::collections::HashMap::new();
    let mut cancelled = std::collections::HashSet::new();
    for event in events {
        match &event.event {
            WbEvent::QueueEdit { seq, text } => {
                edits.insert(*seq, text);
            }
            WbEvent::QueueCancel { seq } => {
                cancelled.insert(*seq);
            }
            _ => {}
        }
    }
    let mut lines = Vec::new();
    for stored in events {
        match &stored.event {
            WbEvent::User { text, from, .. } => {
                if cancelled.contains(&stored.seq) {
                    continue;
                }
                let text = edits.get(&stored.seq).copied().unwrap_or(text);
                let role = if from.is_some() { "Linked session" } else { "User" };
                lines.push(format!("{role}: {text}"));
            }
            WbEvent::Text { text, parent: None, .. } => lines.push(format!("Assistant: {text}")),
            _ => {}
        }
    }
    (!lines.is_empty()).then(|| {
        format!(
            "{lead} Earlier image attachments and tool outputs are not included in this text transcript.\n\n\
         <conversation>\n{}\n</conversation>\n\nThe new message follows.\n\n",
            lines
                .join("\n")
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        )
    })
}
