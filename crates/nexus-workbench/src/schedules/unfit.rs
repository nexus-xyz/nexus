//! Why a schedule was not saved, by the field at fault, so a form can show it there.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unfit {
    /// What was asked for cannot be. The field is named as in the core protocol.
    Refused { field: Option<&'static str>, why: String },
    /// The store did not do it.
    Failed(String),
}

impl Unfit {
    pub(super) fn argument(field: &'static str, why: impl Into<String>) -> Unfit {
        Unfit::Refused {
            field: Some(field),
            why: why.into(),
        }
    }

    pub(super) fn refused(why: impl Into<String>) -> Unfit {
        Unfit::Refused {
            field: None,
            why: why.into(),
        }
    }

    pub(super) fn gone() -> Unfit {
        Unfit::argument("schedule", "That schedule no longer exists.")
    }
}

impl fmt::Display for Unfit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unfit::Refused { why, .. } | Unfit::Failed(why) => f.write_str(why),
        }
    }
}

/// The store's own errors are text.
impl From<String> for Unfit {
    fn from(why: String) -> Unfit {
        Unfit::Failed(why)
    }
}

impl From<Unfit> for String {
    fn from(unfit: Unfit) -> String {
        unfit.to_string()
    }
}
