//! Settings' pages of the account that Desktop and the browser app both draw: each holds what Gateway answered and
//! draws it with Settings' pieces (`nexus-desktop-settings`). The app gives a page its [`Account`]: how to ask Gateway,
//! and where nexus.inc's own pages open.
//!
//! The pages come here from `nexus-desktop-pages` one by one, as each loses what only a computer has.

pub mod repositories;

use std::rc::Rc;

use gpui_kit::*;
use serde_json::Value;

/// Hears the answers of a read. False: nobody listens any more.
pub type Heard = Box<dyn FnMut(Result<Value, String>, &mut App) -> bool>;

/// The signed-in account, as the app that shows a page reaches it.
pub trait Account {
    /// `GET path` of Gateway. `heard` gets what an earlier read kept, if the app keeps any, and then the answer. An error
    /// is a sentence for the person.
    fn read(&self, path: &str, heard: Heard, cx: &mut App);
    /// Opens nexus.inc's page at `path` of the organization, such as `settings/github`.
    fn open_web(&self, path: &str, cx: &mut App);
    /// Whether [`Account::open_web`] leaves this app for a browser, so a page says so.
    fn leaves_for_browser(&self) -> bool;
}

/// A value a page reads from Gateway.
#[derive(Debug, Clone)]
pub enum Load<T> {
    Loading,
    Ready(T),
    Failed(SharedString),
}

impl<T> Load<T> {
    pub fn failure(&self) -> Option<SharedString> {
        match self {
            Load::Failed(why) => Some(why.clone()),
            _ => None,
        }
    }
}

/// Reads `path` and applies each answer to the page, then draws it. A page that closed first hears nothing.
pub fn read<V: 'static>(
    account: &Rc<dyn Account>,
    path: &str,
    cx: &mut Context<V>,
    mut apply: impl FnMut(&mut V, Result<Value, String>, &mut Context<V>) + 'static,
) {
    let page = cx.weak_entity();
    let heard = move |answer, cx: &mut App| {
        page.update(cx, |page, cx| {
            apply(page, answer, cx);
            cx.notify();
        })
        .is_ok()
    };
    account.read(path, Box::new(heard), cx);
}
