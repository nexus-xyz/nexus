use nexus_workbench::{
    acp_profile::ProfileId,
    event::{StoredEvent, UNREADABLE, WbEvent},
    local_acp::{SessionIdentity, summary},
    store::custom::{CustomEvent, CustomEventBody, CustomThread},
};

use super::local_sessions::LocalSession;

pub(super) fn session(thread: CustomThread) -> LocalSession {
    let identity = ProfileId::parse(&thread.profile).map(SessionIdentity::Acp);
    LocalSession {
        profile_name: Some(
            if identity.is_some() {
                "Custom ACP"
            } else {
                "Unreadable ACP profile"
            }
            .into(),
        ),
        identity,
        profile_icon: None,
        summary: summary(thread),
    }
}

pub(super) fn events(thread_id: &str, after: i64, rows: Vec<CustomEvent>) -> Vec<StoredEvent> {
    let unplaced = rows
        .iter()
        .any(|row| row.seq.is_none() && matches!(row.body, CustomEventBody::Gap));
    let events = rows.into_iter().filter_map(|row| row.stored(thread_id));
    let mut events: Vec<_> = events.filter(|event| event.seq > after).collect();
    if unplaced && after <= 0 {
        // Zero marks an unplaced notice on the initial read. It never advances the cursor.
        events.insert(
            0,
            StoredEvent {
                thread_id: thread_id.to_owned(),
                seq: 0,
                at: 0,
                event: WbEvent::notice(UNREADABLE),
            },
        );
    }
    events
}
