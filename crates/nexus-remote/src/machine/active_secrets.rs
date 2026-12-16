use super::*;

#[derive(Default)]
pub(crate) struct ActiveSecrets {
    state: Mutex<Snapshot>,
}
#[derive(Default)]
struct Snapshot {
    requested: u64,
    rows: Option<(Instant, Vec<secret_files::Active>)>,
}
impl ActiveSecrets {
    fn begin(&self) -> u64 {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.requested += 1;
        state.requested
    }
    fn finish(&self, seq: u64, started: Instant, rows: Vec<secret_files::Active>) -> bool {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if seq != state.requested {
            return false;
        }
        state.rows = Some((started, rows));
        true
    }
}

impl Remote {
    pub fn active_secrets(&self, thread: &str) -> Vec<secret_files::Active> {
        let Some(connection) = self.connection() else {
            return vec![];
        };
        let rows = connection.active.state.lock().unwrap_or_else(|e| e.into_inner());
        let Some((received, rows)) = rows.rows.as_ref() else {
            return vec![];
        };
        rows.iter()
            .filter(|r| r.thread == thread)
            .cloned()
            .map(|mut row| {
                row.remaining = row.remaining.saturating_sub(received.elapsed());
                row
            })
            .collect()
    }
}

// Invalidate an outstanding read before scheduling its replacement. A reconnect
// creates a fresh cache even when the same host process answers both hellos.
pub(super) fn refresh_secrets(inner: &Arc<Inner>, connection: &Arc<Connection>) {
    let seq = connection.active.begin();
    let inner = Arc::downgrade(inner);
    let connection = connection.clone();
    tokio::spawn(async move {
        for delay in [0, 1, 3] {
            if delay > 0 {
                tokio::time::sleep(Duration::from_secs(delay)).await;
            }
            let Some(inner) = inner.upgrade() else { return };
            if !inner.current_connection(&connection)
                || connection.active.state.lock().is_ok_and(|state| state.requested != seq)
            {
                return;
            }
            let started = Instant::now();
            let result = tokio::time::timeout(
                Duration::from_secs(5),
                connection.call(secret_files::SNAPSHOT, Value::Null),
            )
            .await;
            let Ok(Ok(value)) = result else { continue };
            let Ok(rows) = serde_json::from_value(value) else {
                return;
            };
            if connection.active.finish(seq, started, rows) && inner.current_connection(&connection) {
                inner.sink.push(&Pushed {
                    event: secret_files::CHANGED.into(),
                    payload: Value::Null,
                });
            }
            return;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn late_reads_cannot_restore_a_revoked_grant() {
        let cache = ActiveSecrets::default();
        let before = cache.begin();
        let after = cache.begin();
        let rows=serde_json::from_value(serde_json::json!([{"id":"old","name":"key","thread":"thread","remaining":{"secs":60,"nanos":0},"removal_failed":false}])).expect("grant");
        assert!(cache.finish(after, Instant::now(), vec![]));
        assert!(!cache.finish(before, Instant::now(), rows));
        assert!(
            cache
                .state
                .lock()
                .expect("state")
                .rows
                .as_ref()
                .expect("snapshot")
                .1
                .is_empty()
        );
    }
}
