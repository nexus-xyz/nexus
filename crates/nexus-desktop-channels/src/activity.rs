//! Conversation previews are scoped to this signed-in view. Neither message text
//! nor Slack search results belong in the preferences file.
mod load;

use super::{Destination, Message, ThreadSummary};
use gpui_kit::Task;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub(super) struct Preview {
    pub id: String,
    pub root: Option<String>,
    pub author: String,
    pub actor: String,
    pub text: String,
    pub time: String,
    pub mention: bool,
    version: u64,
}

impl Preview {
    pub fn from_message(m: &Message, me: Option<&str>) -> Self {
        let text = if m.deleted {
            "Message deleted"
        } else if m.text.trim().is_empty() {
            m.attachments.first().map_or("Attachment", |a| a.name.as_str())
        } else {
            m.text.trim()
        };
        Self {
            id: m.id.clone(),
            root: m.re.clone(),
            author: m
                .by
                .profile
                .clone()
                .or_else(|| m.author.as_ref().map(|a| a.name.clone()))
                .unwrap_or_default(),
            actor: m.by.actor.clone(),
            text: text.chars().take(240).collect::<String>().replace(['\n', '\r'], " "),
            time: m.created_at.clone(),
            version: m.version,
            mention: !m.deleted
                && m.by.actor.as_str() != me.unwrap_or_default()
                && me.is_some_and(|actor| super::mentions::addresses(&m.text, actor)),
        }
    }

    // A slower directory read must never restore edited or deleted text.
    // The service uses numeric ids to order simultaneous posts.
    fn supersedes(&self, old: &Self) -> bool {
        if self.id == old.id {
            self.version > old.version
        } else {
            (&self.time, self.id.len(), &self.id) > (&old.time, old.id.len(), &old.id)
        }
    }

    pub fn destination(&self, path: &str) -> Destination {
        Destination {
            path: Some(path.into()),
            root: self.root.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Topic {
    pub first: Preview,
    pub last: Option<Preview>,
    pub replies: u64,
}

impl Topic {
    pub fn latest(&self) -> &Preview {
        self.last.as_ref().unwrap_or(&self.first)
    }
}

#[derive(Default)]
pub(super) struct Activity {
    pub topics: HashMap<String, HashMap<String, Topic>>,
    pub latest: HashMap<String, Preview>,
    /// Keep a direct mention ahead of subsequent ordinary posts until read.
    pub attention: HashMap<String, Preview>,
    pub order: Vec<Destination>,
    pub list: Option<gpui_kit::ListState>,
    pub unread_only: bool,
    pub drafts_only: bool,
    pub active_draft: bool,
    pub loading: Option<Task<()>>,
    pub refresh_pending: bool,
    pub older: Option<String>,
    pub failed: bool,
}

impl Activity {
    /// The conversation read and unread feed are independent. A late post can
    /// arrive after an edit or deletion, even when the thread is no longer newest.
    fn remember(&mut self, m: &Message, me: Option<&str>, incoming: bool) -> Preview {
        let path = &m.channel;
        let topic = self
            .topics
            .get(path)
            .and_then(|rows| rows.get(m.re.as_ref().unwrap_or(&m.id)));
        if let Some(newer) = [
            self.latest.get(path),
            self.attention.get(path),
            topic.map(|t| &t.first),
            topic.and_then(|t| t.last.as_ref()),
        ]
        .into_iter()
        .flatten()
        .find(|old| old.id == m.id && old.version > m.version)
        {
            return newer.clone();
        }
        let preview = Preview::from_message(m, me);
        if self.latest.get(path).is_none_or(|old| preview.supersedes(old)) {
            self.latest.insert(path.clone(), preview.clone());
        }
        if let Some(old) = self.attention.get(path).filter(|old| old.id == m.id) {
            if preview.supersedes(old) {
                if m.deleted || (old.mention && !preview.mention) {
                    self.attention.remove(path);
                } else {
                    self.attention.insert(path.clone(), preview.clone());
                }
            }
        } else if incoming
            && !m.deleted
            && self.attention.get(path).is_none_or(|old| {
                if old.mention == preview.mention {
                    preview.supersedes(old)
                } else {
                    preview.mention
                }
            })
        {
            self.attention.insert(path.clone(), preview.clone());
        }
        preview
    }

    pub fn note(&mut self, message: &Message, me: Option<&str>, incoming: bool) {
        let preview = self.remember(message, me, incoming);
        let root = message.re.as_ref().unwrap_or(&message.id);
        let Some(topic) = self
            .topics
            .get_mut(&message.channel)
            .and_then(|rows| rows.get_mut(root))
        else {
            return;
        };
        if message.re.is_none() {
            if preview.supersedes(&topic.first) {
                topic.first = preview;
            }
        } else if preview.supersedes(topic.latest()) {
            if topic.latest().id != message.id {
                topic.replies += 1;
            }
            topic.last = Some(preview);
        }
    }

    pub fn snapshot(&mut self, rows: &[ThreadSummary], me: Option<&str>) {
        for row in rows {
            let path = &row.message.channel;
            let first = self.remember(&row.message, me, false);
            let last = row.last.as_ref().map(|m| self.remember(m, me, false));
            if row.replies == 0 {
                continue;
            }
            let topics = self.topics.entry(path.clone()).or_default();
            if let Some(topic) = topics.get_mut(&first.id) {
                if first.supersedes(&topic.first) {
                    topic.first = first;
                }
                if last.as_ref().is_some_and(|p| p.supersedes(topic.latest())) {
                    topic.last = last;
                }
                topic.replies = topic.replies.max(row.replies);
            } else {
                topics.insert(
                    first.id.clone(),
                    Topic {
                        first,
                        last,
                        replies: row.replies,
                    },
                );
            }
        }
    }

    pub fn topic(&self, to: &Destination) -> Option<&Topic> {
        self.topics.get(to.path.as_ref()?)?.get(to.root.as_ref()?)
    }

    pub fn clear_path(&mut self, path: &str) {
        self.topics.remove(path);
        self.latest.remove(path);
        self.attention.remove(path);
        self.order.retain(|to| to.path.as_deref() != Some(path));
        if let Some(list) = &self.list {
            list.reset(self.order.len());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: &str = "nexus:user:me";
    fn message(id: &str, text: &str) -> Message {
        serde_json::from_value(serde_json::json!({
            "id":id, "channel":"design", "text":text,
            "by":{"actor":"nexus:user:sam","principal":"nexus:user:sam"},
            "createdAt":"2026-12-11T10:00:00Z", "version":1, "revision":1
        }))
        .unwrap()
    }

    #[test]
    fn an_edited_mention_loses_priority_and_a_slow_snapshot_cannot_restore_deleted_text() {
        let mut activity = Activity::default();
        let mut mention = message("9", "@[nexus:user:me] please review");
        let mut next = message("10", "Another post");
        activity.note(&mention, Some(ME), true);
        activity.note(&next, Some(ME), true);
        assert!(activity.unread_preview("design").unwrap().mention);
        assert_eq!(activity.latest["design"].id, "10");
        mention.text = "No need".into();
        mention.version += 1;
        activity.note(&mention, Some(ME), false);
        assert_eq!(activity.unread_preview("design").unwrap().id, "10");
        let stale = ThreadSummary {
            message: next.clone(),
            last: None,
            replies: 0,
        };
        next.deleted = true;
        next.version += 1;
        activity.note(&next, Some(ME), false);
        activity.snapshot(&[stale], Some(ME));
        assert_eq!(activity.latest["design"].text, "Message deleted");
    }

    #[test]
    fn a_delayed_post_cannot_restore_a_mention_after_a_newer_snapshot() {
        let mut activity = Activity::default();
        let posted = message("9", "@[nexus:user:me] please review");
        let mut deleted = posted.clone();
        deleted.deleted = true;
        deleted.version += 1;
        activity.snapshot(
            &[ThreadSummary {
                message: deleted,
                last: None,
                replies: 0,
            }],
            Some(ME),
        );
        activity.note(&posted, Some(ME), true);
        let preview = activity.unread_preview("design").unwrap();
        assert!(!preview.mention);
        assert_eq!(preview.text, "Message deleted");

        let mut reply = message("10", "Already reviewed");
        reply.re = Some(posted.id.clone());
        activity.snapshot(
            &[ThreadSummary {
                message: posted.clone(),
                last: Some(reply),
                replies: 1,
            }],
            Some(ME),
        );
        assert_eq!(activity.topics["design"]["9"].first.text, "Message deleted");
        activity.note(&posted, Some(ME), true);
        assert_eq!(activity.unread_preview("design").unwrap().id, "10");
    }

    #[test]
    fn a_live_reply_and_its_echo_count_once_and_do_not_move_backwards() {
        let mut a = Activity::default();
        let root = message("1", "Root");
        let mut first = message("2", "First");
        first.re = Some("1".into());
        let row = ThreadSummary {
            message: root,
            last: Some(first),
            replies: 1,
        };
        a.snapshot(std::slice::from_ref(&row), Some(ME));
        let mut latest = message("3", "Newest");
        latest.re = Some("1".into());
        a.note(&latest, Some(ME), true);
        a.note(&latest, Some(ME), true);
        a.snapshot(&[row], Some(ME));
        let topic = &a.topics["design"]["1"];
        assert_eq!(topic.replies, 2);
        assert_eq!(topic.latest().text, "Newest");
        a.clear_path("design");
        assert!(a.topics.is_empty() && a.latest.is_empty() && a.attention.is_empty());
    }
}
