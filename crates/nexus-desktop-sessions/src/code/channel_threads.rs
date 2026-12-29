//! A Channels conversation owns its cloud session. The owner's sign-in still uses the
//! machine registry, but session navigation must not offer the machine, an alias or a child.
use super::{CloudView, CodeProject, CodeSession, HashSet, Session};

#[derive(Default)]
pub(super) struct ChannelThreads {
    sessions: HashSet<String>,
    machines: HashSet<String>,
    threads: HashSet<String>,
}

fn channel_root(row: &Session) -> bool {
    row.location == Some(nexus_client::sessions::Location::Cloud)
        && row.payer.as_deref() == Some("plan")
        && row.started_by.as_ref().is_some_and(|origin| {
            origin.kind == "room"
                && !origin.id.starts_with('0')
                && !origin.id.is_empty()
                && origin.id.len() <= 19
                && origin.id.bytes().all(|b| b.is_ascii_digit())
        })
}

impl ChannelThreads {
    pub(super) fn learn(&mut self, rows: &[Session]) {
        // Newest first puts a child before its root. Older Gateways can omit rootSessionId.
        for row in rows.iter().filter(|row| channel_root(row)) {
            self.sessions.insert(row.id.clone());
        }
        if self.sessions.is_empty() {
            return;
        }
        loop {
            let before = self.sessions.len();
            for row in rows {
                if self.sessions.contains(&row.id)
                    || row
                        .root_session_id
                        .as_ref()
                        .is_some_and(|id| self.sessions.contains(id))
                    || row
                        .parent_session_id
                        .as_ref()
                        .is_some_and(|id| self.sessions.contains(id))
                {
                    self.sessions.insert(row.id.clone());
                    self.machines
                        .extend(row.machine_id().filter(|id| !id.is_empty()).map(str::to_owned));
                    self.threads
                        .extend(row.thread_id.iter().filter(|id| !id.is_empty()).cloned());
                }
            }
            if self.sessions.len() == before {
                break;
            }
        }
    }

    pub(super) fn contains(&self, id: &str) -> bool {
        self.sessions.contains(id) || self.machines.contains(id) || self.threads.contains(id)
    }

    pub(super) fn machine(&self, view: &CloudView) -> bool {
        self.machines.contains(&view.id)
            || view
                .info
                .session_id
                .as_ref()
                .is_some_and(|id| self.sessions.contains(id))
            || view.info.thread_id.as_ref().is_some_and(|id| self.threads.contains(id))
    }

    pub(super) fn listed(&self, row: &CodeSession) -> bool {
        !self.contains(&row.id)
            && !row.machine.as_ref().is_some_and(|id| self.machines.contains(id))
            && !row.parent.as_ref().is_some_and(|id| self.contains(id))
    }

    pub(super) fn filter(&self, projects: &mut Vec<CodeProject>) {
        if self.sessions.is_empty() {
            return;
        }
        projects.retain_mut(|project| {
            let before = project.sessions.len();
            project.sessions.retain(|row| self.listed(row));
            project
                .machine
                .as_ref()
                .is_none_or(|id| !self.machines.contains(id) && (before == 0 || !project.sessions.is_empty()))
        });
    }
}
