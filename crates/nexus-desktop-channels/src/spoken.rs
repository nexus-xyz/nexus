//! What is open, in words, for a window whose text a screen reader cannot reach: the browser app keeps a copy of it in
//! its page.
use super::Channels;

/// The open channel, conversation or thread.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spoken {
    /// Tells one place from another. Empty while nothing is open.
    pub place: String,
    pub title: String,
    pub messages: Vec<Said>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub who: String,
    /// As written, in Markdown.
    pub text: String,
}

impl Channels {
    pub fn spoken(&self) -> Spoken {
        let Some(path) = &self.destination.path else {
            return Spoken::default();
        };
        let title = self.path_label(path);
        let said = |message: &nexus_board_client::Message| Said {
            who: self.author_name(message).to_owned(),
            text: if message.deleted {
                "Message deleted".into()
            } else {
                message.text.clone()
            },
        };
        match &self.destination.root {
            Some(root) => Spoken {
                place: format!("{path} {root}"),
                title: format!("Thread in {title}"),
                messages: self.thread.iter().map(said).collect(),
            },
            None => Spoken {
                place: path.clone(),
                title,
                messages: self.roots.iter().map(|root| said(&root.message)).collect(),
            },
        }
    }
}
