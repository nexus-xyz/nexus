//! The private pane uses the signed-in Nexus client. Each channel or thread
//! gets its own conversation and text draft. There is no Board send path here.
//! The talk with Nexus itself (`nexus/chat.rs`) has the `native` feature: the browser app has no private pane yet.
use super::*;
#[cfg(feature = "native")]
mod chat;

pub(super) struct Assistant {
    pub open: bool,
    pub input: Entity<TextareaState>,
    #[cfg(feature = "native")]
    pub chats: HashMap<Destination, chat::Chat>,
    drafts: HashMap<Destination, String>,
    #[cfg(feature = "native")]
    running: HashMap<Destination, Task<()>>,
    _typing: Subscription,
}

impl Assistant {
    pub fn new(window: &mut Window, cx: &mut Context<Channels>) -> Self {
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 4)
                .submit_on_enter(true)
                .placeholder("Ask Nexus privately")
        });
        let typing = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, w, cx| match event {
            InputEvent::PressEnter { shift: false, .. } => this.ask_nexus(w, cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        });
        Self {
            open: false,
            input,
            #[cfg(feature = "native")]
            chats: HashMap::new(),
            drafts: HashMap::new(),
            #[cfg(feature = "native")]
            running: HashMap::new(),
            _typing: typing,
        }
    }

    pub fn select(
        &mut self,
        before: &Destination,
        after: &Destination,
        window: &mut Window,
        cx: &mut Context<Channels>,
    ) {
        let text = self.input.read(cx).value().to_string();
        if !text.is_empty() {
            self.drafts.insert(before.clone(), text);
        }
        let draft = self.drafts.remove(after).unwrap_or_default();
        self.input.update(cx, |input, cx| input.set_value(draft, window, cx));
        self.open = false;
    }
}

impl Channels {
    pub(super) fn agent_available(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|s| cfg!(feature = "native") && s.agent && s.account.current())
            && self
                .destination
                .path
                .as_deref()
                .is_some_and(|p| !p.starts_with("dm/") && self.directory.room(p).is_none())
    }

    pub fn toggle_nexus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.unread.menu = None;
        if self.nexus.open {
            self.nexus.open = false;
            self.focus_current(window, cx);
        } else if self.agent_available() && self.conversations.mode.is_none() && !self.link.expanded {
            self.nexus.open = true;
            self.channel_box.editor.picker = None;
            self.reply_box.editor.picker = None;
            self.reacting = None;
            self.deleting = None;
            let context = if self.destination.root.is_some() {
                "this thread".to_owned()
            } else {
                format!("#{}", self.channel_title())
            };
            self.nexus.input.update(cx, |input, cx| {
                input.set_placeholder(format!("Ask privately about {context}…"), window, cx);
                input.focus(window, cx);
            });
        }
        cx.notify();
    }

    #[cfg(not(feature = "native"))]
    fn ask_nexus(&mut self, _: &mut Window, _: &mut Context<Self>) {}
}
