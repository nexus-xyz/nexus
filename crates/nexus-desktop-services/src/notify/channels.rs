//! Keep the destination inside this process. Neither the OS tag nor the lock screen contains
//! a workspace URL, channel name, author, or message contents.
use super::{STATE, Shown, State, notify_rules, now_ms, settings};
use std::collections::VecDeque;

const KEEP: usize = 128;

#[derive(Clone, PartialEq, Eq)]
pub struct ChannelMention {
    /// Exact Board and signed-in actor, the same key as the local read marks.
    pub scope: String,
    pub path: String,
    pub root: String,
    pub message: String,
}

#[derive(Default)]
pub(super) struct Recent(VecDeque<(String, ChannelMention)>);

pub fn channel_clicked(tag: &str) -> Option<ChannelMention> {
    STATE.get()?.channel_opens.lock().ok()?.get(tag)
}

pub fn channel_mention(target: ChannelMention) {
    if let Some(state) = STATE.get() {
        state.channel_mention(target);
    }
}

impl Recent {
    fn get(&self, tag: &str) -> Option<ChannelMention> {
        self.0.iter().find(|(key, _)| key == tag).map(|(_, at)| at.clone())
    }

    fn remember(&mut self, tag: &str, target: ChannelMention) -> bool {
        if self
            .0
            .iter()
            .any(|(_, at)| at.scope == target.scope && at.message == target.message)
        {
            return false;
        }
        if self.0.len() >= KEEP {
            self.0.pop_front();
        }
        self.0.push_back((tag.to_owned(), target));
        true
    }
}

impl State {
    fn channel_mention(&self, target: ChannelMention) {
        if !notify_rules::organization_allowed(&settings(), Some("channels"), now_ms()) {
            return;
        }
        let Some(tag) = self.tag("channel") else { return };
        if !self
            .channel_opens
            .lock()
            .is_ok_and(|mut recent| recent.remember(&tag, target))
        {
            return;
        }
        if self
            .out
            .unbounded_send(Shown {
                tag,
                title: "Nexus".into(),
                body: "You were mentioned in Chat.".into(),
                actions: Vec::new(),
            })
            .is_err()
        {
            log::debug!("Notification receiver closed before a mention");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mention() -> ChannelMention {
        ChannelMention {
            scope: "private-workspace actor".into(),
            path: "dm/secret".into(),
            root: "root-id".into(),
            message: "reply-id".into(),
        }
    }

    #[test]
    fn same_mention_in_two_windows_has_one_generic_alert_and_an_exact_target() {
        let (state, mut notices) = State::new();
        state.channel_mention(mention());
        state.channel_mention(mention());
        let shown = notices.try_recv().expect("one mention");
        assert!(notices.try_recv().is_err());
        assert!(!format!("{shown:?}").contains("secret"));
        assert!(!format!("{shown:?}").contains("private-workspace"));
        assert!(state.channel_opens.lock().unwrap().get(&shown.tag) == Some(mention()));
        state.channel_mention(ChannelMention {
            scope: "another actor".into(),
            ..mention()
        });
        assert!(notices.try_recv().is_ok());
    }

    #[test]
    fn old_targets_expire_without_reusing_their_tags() {
        let mut recent = Recent::default();
        for i in 0..=KEEP {
            assert!(recent.remember(
                &i.to_string(),
                ChannelMention {
                    message: i.to_string(),
                    ..mention()
                }
            ));
        }
        assert!(recent.get("0").is_none());
        assert!(recent.get("1").is_some());
    }
}
