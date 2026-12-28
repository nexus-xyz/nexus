//! Verify the selected account for Reconnect, or a new identity for Add account.

use super::*;
use std::collections::HashSet;
use std::time::Duration;

const EVERY: Duration = Duration::from_secs(3);
const TIMEOUT: Duration = Duration::from_secs(300);

struct ReturnCheck {
    connector: String,
    scope: &'static str,
    reconnect: Option<String>,
    before: HashSet<String>,
}

impl ReturnCheck {
    fn start(connector: String, scope: &'static str, reconnect: Option<String>, accounts: &[Connection]) -> Self {
        // Add must not count a previously inactive account. Reconnect requires the selected ID to become active.
        let before = accounts
            .iter()
            .filter(|item| item.connector == connector && item.scope == scope)
            .filter(|item| reconnect.is_none() || (!item.needs_reconnect && !item.suspended))
            .map(|item| item.account.clone())
            .collect();
        Self {
            connector,
            scope,
            reconnect,
            before,
        }
    }

    fn confirmed(&self, accounts: &[Connection]) -> bool {
        accounts.iter().any(|item| {
            item.connector == self.connector
                && item.scope == self.scope
                && !item.needs_reconnect
                && !item.suspended
                && self.reconnect.as_ref().is_none_or(|id| id == &item.account)
                && !self.before.contains(&item.account)
        })
    }
}

/// The display parser accepts incomplete legacy rows. An incomplete row cannot prove that an account is active.
pub(super) fn snapshot(answer: &Value) -> Result<Vec<Connection>, String> {
    let invalid = || "Could not verify the account list. Refresh to try again.".to_string();
    let items = answer
        .get("connections")
        .and_then(Value::as_array)
        .ok_or_else(invalid)?;
    if items.iter().any(|item| {
        !matches!(item.get("scope").and_then(Value::as_str), Some("user" | "org"))
            || !matches!(
                item.get("status").and_then(Value::as_str),
                Some("active" | "needs_reconnect")
            )
            || item.get("suspended").is_some_and(|flag| !flag.is_boolean())
    }) {
        return Err(invalid());
    }
    let accounts = parse_connections(answer);
    let mut seen = HashSet::new();
    if accounts.len() != items.len()
        || accounts.iter().zip(items).any(|(row, raw)| {
            raw["account"] != row.account
                || raw["connector"] != row.connector
                || !seen.insert((&row.connector, &row.scope, &row.account))
        })
    {
        return Err(invalid());
    }
    Ok(accounts)
}

impl ConnectorsPage {
    /// Read immediately before opening the browser. A prior account edit can still be refreshing the gallery.
    pub(super) fn open_consent(
        &mut self,
        url: String,
        connector: String,
        scope: &'static str,
        reconnect: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.me, Load::Ready(rights) if rights.own) {
            crate::external_link::open(&url, cx);
            self.done(
                &connector,
                Ok("Approve in your browser. You cannot verify accounts here.".into()),
            );
            return;
        }
        let revision = self.revision;
        self.accounts_revision += 1;
        let baseline = self.accounts_revision;
        let request = self.ctx.gateway.query(nexus_client::connectors::CONNECTIONS.into());
        fetch(cx, request, move |page, answer, cx| {
            if page.revision != revision || !page.ctx.gateway.current() {
                page.busy = None;
                return;
            }
            if page.accounts_revision != baseline {
                page.done(&connector, Err("The account list changed. Start sign-in again.".into()));
                return;
            }
            crate::external_link::open(&url, cx);
            let next = match answer.and_then(|answer| snapshot(&answer)) {
                Ok(accounts) => {
                    let waiting = if reconnect.is_some() {
                        "Waiting for the selected account to reconnect."
                    } else {
                        "Waiting for a new active account."
                    };
                    let check = ReturnCheck::start(connector.clone(), scope, reconnect, &accounts);
                    page.watch_oauth(check, cx);
                    page.connections = Load::Ready(accounts);
                    page.update_gallery();
                    waiting
                }
                Err(_) => "Could not verify the account list. Refresh after approval.",
            };
            page.done(&connector, Ok(format!("Approve in your browser. {next}")));
        });
    }

    fn watch_oauth(&mut self, check: ReturnCheck, cx: &mut Context<Self>) {
        let deadline = cx.background_executor().now() + TIMEOUT;
        let scope = check.scope;
        let authorized = move |page: &Self| matches!(page.me, Load::Ready(rights) if rights.own && (scope == "user" || rights.manage));
        self._oauth_poll = cx.spawn(async move |page, cx| {
            use futures::future::{Either, select};
            let mut delay = EVERY;
            loop {
                let left = deadline.saturating_duration_since(cx.background_executor().now());
                cx.background_executor().timer(delay.min(left)).await;
                delay = crate::wakeups::pace(EVERY, cx);
                let left = deadline.saturating_duration_since(cx.background_executor().now());
                if left.is_zero() {
                    break;
                }
                // Refresh changes the page revision. Keep the original deadline and wait for fresh rights.
                let Ok(Some(request)) = page.update(cx, |page, _| {
                    if !page.ctx.gateway.current() {
                        return None;
                    }
                    if matches!(page.me, Load::Loading) || matches!(page.connections, Load::Loading) {
                        return Some(None);
                    }
                    if !authorized(page) {
                        return None;
                    }
                    page.accounts_revision += 1;
                    Some(Some((
                        page.accounts_revision,
                        page.ctx.gateway.query(nexus_client::connectors::CONNECTIONS.into()),
                    )))
                }) else {
                    return;
                };
                let Some((epoch, request)) = request else { continue };
                let Either::Left((answer, _)) = select(request, cx.background_executor().timer(left)).await else {
                    break;
                };
                if cx.background_executor().now() >= deadline {
                    break;
                }
                let result = page.update(cx, |page, cx| {
                    if !page.ctx.gateway.current() {
                        return true;
                    }
                    if page.accounts_revision != epoch {
                        return false;
                    }
                    if !authorized(page) {
                        return true;
                    }
                    let answer = answer.and_then(|raw| snapshot(&raw));
                    let active = answer.as_ref().is_ok_and(|items| check.confirmed(items));
                    refreshed(
                        &mut page.connections,
                        answer.map_err(|error| plain(&error)),
                        &mut page.refresh_errors,
                        "connections",
                    );
                    page.update_gallery();
                    if active {
                        if check.connector == "github" && check.scope == "user" {
                            cx.set_global(crate::CloudSetupChanged);
                        }
                        page.notice = Some((check.connector.clone(), Ok("The account is active.".into())));
                    }
                    cx.notify();
                    active
                });
                if !matches!(result, Ok(false)) {
                    return;
                }
            }
            let _ = page.update(cx, |page, cx| {
                if authorized(page) && page.ctx.gateway.current() {
                    page.notice = Some((
                        check.connector,
                        Err("Could not confirm the account. Refresh to check again.".into()),
                    ));
                    cx.notify();
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn a_reconnect_counts_but_another_scope_or_suspended_account_does_not() {
        let mut rows = json!({"connections":[
            {"connector":"one","scope":"user","account":"a","status":"active"},
            {"connector":"one","scope":"user","account":"b","status":"needs_reconnect"}
        ]});
        let baseline = snapshot(&rows).unwrap();
        let check = ReturnCheck::start("one".into(), "user", Some("b".into()), &baseline);
        let add = ReturnCheck::start("one".into(), "user", None, &baseline);
        let other = json!({"connections":[{"connector":"one","scope":"user","account":"c","status":"active"}]});
        assert!(add.confirmed(&snapshot(&other).unwrap()));
        assert!(!check.confirmed(&snapshot(&other).unwrap()));
        for change in [
            json!({"connector":"one","scope":"org","account":"b","status":"active"}),
            json!({"connector":"one","scope":"user","account":"b","status":"active","suspended":true}),
            json!({"connector":"two","scope":"user","account":"b","status":"active"}),
        ] {
            rows["connections"][1] = change;
            assert!(!check.confirmed(&snapshot(&rows).unwrap()));
        }
        rows["connections"][1]["connector"] = json!("one");
        let active = snapshot(&rows).unwrap();
        assert!(check.confirmed(&active));
        assert!(!add.confirmed(&active));
        assert!(!ReturnCheck::start("one".into(), "user", Some("b".into()), &active).confirmed(&active));
        let mut ambiguous = rows.clone();
        ambiguous["connections"][0]["account"] = json!("b");
        assert!(snapshot(&ambiguous).is_err());
        ambiguous["connections"][0]["account"] = json!(" a ");
        assert!(snapshot(&ambiguous).is_err());
        for key in ["scope", "status", "account", "suspended"] {
            let mut invalid = rows.clone();
            invalid["connections"][1][key] = Value::Null;
            assert!(snapshot(&invalid).is_err());
        }
    }
}
