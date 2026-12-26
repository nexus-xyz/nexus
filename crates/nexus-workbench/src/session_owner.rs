//! Whose a session is: the organization it is scoped to, and the person there who made it. Two people of one
//! organization can use one computer login, one after the other, and each sees their own sessions.
//!
//! `Workbench::in_scope` is the one place that decides. It takes a [`SessionOwner`], which comes only
//! from a session, so nothing can ask with the organization alone.
//!
//! It sorts sessions for people who share a computer login. It is not a protection between them.

/// Who made a session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Maker {
    /// Nobody is named: it was made with no account, or before Nexus kept this. Everyone of its organization sees it.
    #[default]
    Anyone,
    /// The person, by their id in Gateway.
    Person(String),
    /// The person of the sign-in with this fingerprint. Gateway has not said yet who that is.
    SignIn(String),
}

/// The organization's scope ([`crate::session_scope`]) and the person. It reads as the scope's text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionOwner {
    scope: String,
    maker: Maker,
}

impl SessionOwner {
    pub fn new(scope: impl Into<String>, maker: Maker) -> SessionOwner {
        SessionOwner {
            scope: scope.into(),
            maker,
        }
    }

    pub fn scope(&self) -> &str {
        &self.scope
    }

    pub fn maker(&self) -> &Maker {
        &self.maker
    }
}

/// A session that names nobody.
impl<S: Into<String>> From<S> for SessionOwner {
    fn from(scope: S) -> SessionOwner {
        SessionOwner::new(scope, Maker::Anyone)
    }
}

impl std::ops::Deref for SessionOwner {
    type Target = str;

    fn deref(&self) -> &str {
        &self.scope
    }
}

/// Who is signed in on this computer now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Viewer {
    /// The host does not tell people apart: a server or a cloud machine, which has one owner.
    #[default]
    Whoever,
    /// Signed out, or with a credential that is no person's.
    Nobody,
    Person(String),
    /// The person of this sign-in's fingerprint, whom Gateway has not named yet.
    Unnamed(String),
}

impl Viewer {
    /// Whether a session by `maker`, in the viewer's own organization, is one of theirs. `named` says whom Gateway
    /// named for a sign-in.
    pub fn sees(&self, maker: &Maker, named: impl Fn(&str) -> Option<String>) -> bool {
        match (self, maker) {
            (Viewer::Whoever, _) | (_, Maker::Anyone) => true,
            (Viewer::Nobody, _) | (Viewer::Unnamed(_), Maker::Person(_)) => false,
            (Viewer::Person(me), Maker::Person(person)) => me == person,
            (Viewer::Person(me), Maker::SignIn(sign_in)) => named(sign_in).is_some_and(|person| person == *me),
            (Viewer::Unnamed(mine), Maker::SignIn(sign_in)) => mine == sign_in,
        }
    }

    pub fn person(&self) -> Option<&str> {
        match self {
            Viewer::Person(person) => Some(person),
            _ => None,
        }
    }

    /// The fingerprint of a sign-in that Gateway has not named yet.
    pub fn unnamed(&self) -> Option<&str> {
        match self {
            Viewer::Unnamed(sign_in) => Some(sign_in),
            _ => None,
        }
    }

    /// Who makes a session now.
    pub fn maker(&self) -> Maker {
        match self {
            Viewer::Whoever | Viewer::Nobody => Maker::Anyone,
            Viewer::Person(person) => Maker::Person(person.clone()),
            Viewer::Unnamed(sign_in) => Maker::SignIn(sign_in.clone()),
        }
    }
}
