use super::Identity;

pub(super) struct Owner<'a> {
    pub(super) identity: &'a Identity,
    pub(super) scope: &'a str,
    pub(super) current: bool,
}

pub(super) struct AccountRead<'a> {
    pub(super) identity: &'a Identity,
    pub(super) scope: &'a str,
    pub(super) same_runner: bool,
}

pub(super) enum Event<'a> {
    AccountRead(Option<AccountRead<'a>>),
    CredentialsChanged,
    SignedOut,
    IdentityChanged(Option<&'a Identity>),
    ScopeChanged(&'a str),
    WindowClosed { main_windows_left: bool },
    Teardown,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Change {
    Keep,
    Suspend,
    Rebind,
    Replace,
    Withdraw,
}

pub(super) fn transition(owner: Option<Owner<'_>>, event: Event<'_>) -> Change {
    use Change::{Keep, Rebind, Replace, Suspend, Withdraw};
    let withdraw = match event {
        Event::AccountRead(None) => return Keep,
        Event::AccountRead(Some(read)) => {
            return match owner.filter(|owner| read.same_runner && owner.scope == read.scope) {
                Some(owner) if owner.current && owner.identity == read.identity => Keep,
                Some(owner) if owner.identity.same_person(read.identity) => Rebind,
                _ => Replace,
            };
        }
        Event::CredentialsChanged => {
            return if owner.is_some_and(|owner| !owner.current) {
                Suspend
            } else {
                Keep
            };
        }
        Event::SignedOut => owner.is_some(),
        Event::IdentityChanged(identity) => {
            return match (owner, identity) {
                (None, _) => Keep,
                (Some(owner), Some(next)) if owner.current && owner.identity == next => Keep,
                (Some(owner), Some(next)) if owner.identity.same_person(next) => Suspend,
                (Some(_), _) => Withdraw,
            };
        }
        Event::ScopeChanged(scope) => owner.is_some_and(|owner| owner.scope != scope),
        Event::WindowClosed { main_windows_left } => owner.is_some() && !main_windows_left,
        Event::Teardown => owner.is_some(),
    };
    if withdraw { Withdraw } else { Keep }
}

#[cfg(test)]
mod tests;
