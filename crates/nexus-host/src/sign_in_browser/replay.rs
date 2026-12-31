//! The tab's request to a sign-in's loopback callback, sent to the command's port on this machine. Only that request:
//! its address must be the callback's ([`Callback::matches`]), and only `GET` and a `POST` form go. A redirect to the
//! same callback is followed here. One that leaves the machine goes back to the tab.

use std::time::Duration;

use nexus_workbench::browser_routing::sign_in::{Callback, Caught};
use url::Url;

/// How long the command's server may take to answer.
const WAIT: Duration = Duration::from_secs(30);
/// The largest form a `POST` callback carries.
const MAX_BODY: usize = 64 * 1024;
/// How many redirects to the same callback are followed.
const HOPS: usize = 3;

/// How the command's server answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Reached {
    pub status: u16,
    /// Where it sent the browser next, when that is a web page off this machine.
    pub location: Option<String>,
}

/// Sends `caught` to the command that waits on `callback`.
pub(super) async fn send(callback: &Callback, caught: &Caught) -> Result<Reached, String> {
    let mut url = Url::parse(&caught.url).map_err(|_| "The page's return address is not a link.".to_owned())?;
    if !callback.matches(&url) {
        return Err("The page returned to another address than the sign-in named.".into());
    }
    let post = match caught.method.as_str() {
        "GET" => false,
        "POST" => true,
        _ => {
            return Err(format!(
                "Nexus does not send a {} request to the command.",
                caught.method
            ));
        }
    };
    let body = caught.body.clone().filter(|_| post).unwrap_or_default();
    if body.len() > MAX_BODY {
        return Err("The page sent the command too much.".into());
    }
    nexus_client::install_tls();
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(WAIT)
        .build()
        .map_err(|error| error.to_string())?;
    let mut request = to_machine(&client, &url, post, &body, caught.content_type.as_deref());
    for _ in 0..=HOPS {
        let answer = request
            .send()
            .await
            .map_err(|_| format!("The command stopped listening on port {}.", callback.port))?;
        let status = answer.status().as_u16();
        let next = answer
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|location| url.join(location).ok());
        match next {
            Some(next) if answer.status().is_redirection() && callback.matches(&next) => {
                url = next;
                request = to_machine(&client, &url, false, "", None);
            }
            next => {
                let location = next
                    .filter(|next| answer.status().is_redirection() && leaves(next))
                    .map(String::from);
                return Ok(Reached { status, location });
            }
        }
    }
    Err("The command sent the page in circles.".into())
}

/// The request to the command's own port: the tab's path and query, on `localhost`.
fn to_machine(
    client: &reqwest::Client,
    url: &Url,
    post: bool,
    body: &str,
    content_type: Option<&str>,
) -> reqwest::RequestBuilder {
    let mut target = url.clone();
    // The tab may have used 127.0.0.1 or [::1]: the command listens on one of them, and `localhost` finds it.
    let _ = target.set_host(Some("localhost"));
    if !post {
        return client.get(target);
    }
    let content_type = content_type
        .filter(|value| value.len() <= 256 && !value.chars().any(char::is_control))
        .unwrap_or("application/x-www-form-urlencoded");
    client
        .post(target)
        .header(reqwest::header::CONTENT_TYPE, content_type)
        .body(body.to_owned())
}

/// Whether the tab may go to `url` next: a web page off this machine.
fn leaves(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && nexus_workbench::browser_routing::site::site_of(url.as_str())
            .is_some_and(|site| site.as_str() != nexus_workbench::browser_routing::site::THIS_COMPUTER)
}

#[cfg(test)]
#[path = "replay_tests.rs"]
mod tests;
