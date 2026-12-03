//! Gateway's audit log routes.
//!
//! Each path is named once here. The caller builds and encodes its own filter string (`since=...&actor=...`) and
//! sends the call with its own transport.

/// `GET`: the audit log, newest first.
pub const LOG: &str = "/v1/audit";
/// `GET`: every event the filters match, as CSV.
pub const EXPORT: &str = "/v1/audit/export.csv";

/// `GET`: one page of the log. `filters` is the caller's query (no `?`), empty for none.
pub fn page(filters: &str, limit: usize) -> String {
    if filters.is_empty() {
        format!("{LOG}?limit={limit}")
    } else {
        format!("{LOG}?{filters}&limit={limit}")
    }
}

/// `GET`: the page after `cursor`. `cursor` is already encoded by the caller.
pub fn page_after(filters: &str, limit: usize, cursor: &str) -> String {
    format!(
        "{LOG}?{}{}limit={limit}&cursor={cursor}",
        filters,
        if filters.is_empty() { "" } else { "&" },
    )
}

/// `GET`: the CSV of every event the filters match. `filters` is the caller's query (no `?`), empty for none.
pub fn export(filters: &str) -> String {
    if filters.is_empty() {
        EXPORT.into()
    } else {
        format!("{EXPORT}?{filters}")
    }
}

#[cfg(test)]
#[path = "audit_tests.rs"]
mod tests;
