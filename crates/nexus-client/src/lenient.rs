//! Lenient reads of Gateway's answers, shared by the typed route modules ([`crate::billing`], [`crate::connectors`],
//! [`crate::team`]).
//!
//! They read the way the desktop read the raw JSON with `.get()`: a field that is missing or has the wrong type reads
//! as absent, a list that is not a list reads as empty, and a list item that is not an object is dropped. So an older or
//! newer Gateway never fails a whole answer.

use serde::Deserialize;
use serde::de::{DeserializeOwned, Deserializer};
use serde_json::Value;

/// Read an answer into its shape. An answer that is not an object reads as the empty shape.
pub(crate) fn read<T: DeserializeOwned + Default>(answer: &Value) -> T {
    object(answer).unwrap_or_default()
}

/// `value` as `T` when it is an object that reads, else `None`.
pub(crate) fn object<T: DeserializeOwned>(value: &Value) -> Option<T> {
    if value.is_object() {
        T::deserialize(value).ok()
    } else {
        None
    }
}

/// A value of the wrong type reads as the default (`None` for an `Option`).
pub(crate) fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(
    deserializer: D,
) -> Result<T, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(T::deserialize(&value).unwrap_or_default())
}

/// An object that reads, or `None`.
pub(crate) fn optional_object<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Ok(object(&Value::deserialize(deserializer)?))
}

/// A list of objects: a non-list is empty, and an item that is not an object is dropped.
pub(crate) fn objects<'de, D: Deserializer<'de>, T: DeserializeOwned>(deserializer: D) -> Result<Vec<T>, D::Error> {
    Ok(match Value::deserialize(deserializer)? {
        Value::Array(items) => items.iter().filter_map(object).collect(),
        _ => Vec::new(),
    })
}

/// A list of strings: a non-list is empty, and an item that is not a string is dropped.
pub(crate) fn strings<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    Ok(match Value::deserialize(deserializer)? {
        Value::Array(items) => items
            .into_iter()
            .filter_map(|item| item.as_str().map(String::from))
            .collect(),
        _ => Vec::new(),
    })
}

/// A list's first item, when it is a string.
pub(crate) fn first_string<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    Ok(match Value::deserialize(deserializer)? {
        Value::Array(items) => items.first().and_then(Value::as_str).map(String::from),
        _ => None,
    })
}
