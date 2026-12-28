use std::fmt;

use serde_json::Value;
use tokio::io::{AsyncBufRead, AsyncWrite};

use super::Connection;

#[derive(Debug, PartialEq, Eq)]
pub enum ApiKey {
    Environment,
    Saved,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Account {
    Subscription { tier_name: String },
    NoActivePlan,
    ApiKey(ApiKey),
    CloudProvider,
    SignedOut,
    NotChecked(String),
}

impl fmt::Display for Account {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Subscription { tier_name } => write!(f, "Muse Code is signed in to {tier_name}."),
            Self::NoActivePlan => f.write_str("Muse Code is signed in without an active subscription."),
            Self::ApiKey(ApiKey::Environment) => {
                f.write_str("Muse Code uses an API key from its environment and bills runs to that key.")
            }
            Self::ApiKey(ApiKey::Saved) => f.write_str("Muse Code has a saved API key and bills runs to that key."),
            Self::CloudProvider => f.write_str("Muse Code uses a cloud endpoint and bills runs through that provider."),
            Self::SignedOut => f.write_str("Muse Code is not signed in. Run `muse login` in a terminal."),
            Self::NotChecked(reason) => write!(f, "Nexus could not check the Muse Code account. {reason}"),
        }
    }
}

/// Check which credential Muse would use on this connection before any session starts.
pub async fn read_account<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut Connection<R, W>,
) -> Account {
    result(connection).await.unwrap_or_else(Account::NotChecked)
}

async fn result<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut Connection<R, W>,
) -> Result<Account, String> {
    let account = connection.call("account/read", None).await?;
    let state = account["state"]
        .as_str()
        .ok_or_else(|| invalid("account/read", "state"))?;
    let required = account["credentialRequired"]
        .as_bool()
        .ok_or_else(|| invalid("account/read", "credentialRequired"))?;
    let known = match state {
        "apiKey" => Account::ApiKey(ApiKey::Saved),
        "envKey" => Account::ApiKey(ApiKey::Environment),
        "loggedOut" => Account::SignedOut,
        "accountLogin" if required => {
            // Muse limits fresh usage reads. Make one request and use the subscription fields it returns.
            let usage = connection.call("usage/refresh", None).await?;
            return subscription(&usage);
        }
        "accountLogin" => Account::CloudProvider,
        _ => return Err(invalid("account/read", "state")),
    };
    Ok(if required { known } else { Account::CloudProvider })
}

fn subscription(usage: &Value) -> Result<Account, String> {
    match usage["subscriptionActive"].as_bool() {
        Some(false) => Ok(Account::NoActivePlan),
        Some(true) => {
            let name = usage["tierName"]
                .as_str()
                .filter(|name| !name.trim().is_empty())
                .ok_or_else(|| invalid("usage/refresh", "tierName"))?;
            Ok(Account::Subscription { tier_name: name.into() })
        }
        None => Err(invalid("usage/refresh", "subscriptionActive")),
    }
}

fn invalid(method: &str, field: &str) -> String {
    format!("Muse Code {method} returned a missing or invalid {field}.")
}
