//! `nexus auth login` with nothing to type: the browser gives its answer back to this computer (RFC 8252, 7.3). The
//! CLI listens on a free port of 127.0.0.1, opens Nexus UI's sign-in page there, and the person presses Continue. The
//! page sends a code to that port, and only this run can use it: it holds the verifier (PKCE, RFC 7636).
//!
//! So a link that somebody else sends is worth nothing to them: the answer goes to the computer that opened it. A
//! browser on another computer cannot reach this one, so over SSH, with `--no-browser`, or on a Gateway from before
//! this, the sign-in shows a code to type (`cli.rs`, `device_login`).

use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

/// The one path of the address. Gateway names it too (`cliSignIn.redirectPath`), and it must be the same.
const PATH: &str = "/auth/callback";
/// As long as Nexus UI remembers a sign-in that began on its page.
pub const TIME: Duration = Duration::from_secs(10 * 60);
/// How long one connection may take to send its request, and the longest request read.
const REQUEST_TIME: Duration = Duration::from_secs(2);
const REQUEST_BYTES: usize = 8 * 1024;

/// Whether a browser that this run opens is on this computer: not over SSH, and on Linux only with a screen.
pub fn browser_is_here(env: &HashMap<String, String>, os: &str) -> bool {
    let set = |name: &str| env.get(name).is_some_and(|value| !value.is_empty());
    let remote = [
        "SSH_CONNECTION",
        "SSH_CLIENT",
        "SSH_TTY",
        "CODESPACES",
        "REMOTE_CONTAINERS",
    ];
    !remote.into_iter().any(set) && (matches!(os, "macos" | "windows") || set("DISPLAY") || set("WAYLAND_DISPLAY"))
}

/// The sign-in page of the Gateway at `url`, from its `GET /`. `None`: it does not say that it has one for the CLI.
pub fn page(about: &Value, url: &str) -> Option<String> {
    let fact = about.get("cliSignIn")?;
    let authorize = fact.get("authorize")?.as_str()?;
    let plain = authorize.starts_with('/')
        && !authorize.starts_with("//")
        && authorize
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_'));
    (plain && fact.get("redirectPath")?.as_str()? == PATH).then(|| format!("{url}{authorize}"))
}

fn secret() -> String {
    URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>())
}

fn hash(text: &str) -> [u8; 32] {
    Sha256::digest(text.as_bytes()).into()
}

/// One sign-in that waits for the browser.
#[derive(Debug)]
pub struct Waiting {
    listener: TcpListener,
    /// What the browser opens.
    pub url: String,
    redirect: String,
    host: String,
    state: String,
    verifier: String,
}

/// The browser's answer. Its tab waits until [`Answer::end`].
#[derive(Debug)]
pub struct Answer {
    /// `POST /v1/auth/token`'s body.
    pub body: Value,
    tab: TcpStream,
}

impl Answer {
    /// Sends the tab on to `page`, so the address with the code does not stay in it.
    pub fn end(mut self, page: &str) {
        let _ = write!(
            self.tab,
            "HTTP/1.1 303 See Other\r\nlocation: {page}\r\ncache-control: no-store\r\nreferrer-policy: no-referrer\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
        );
    }
}

impl Waiting {
    /// Listens on 127.0.0.1 and a free port, for one sign-in of `client` on `page`.
    pub fn start(page: &str, client: &str, client_id: &str) -> std::io::Result<Waiting> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let host = format!("127.0.0.1:{}", listener.local_addr()?.port());
        let redirect = format!("http://{host}{PATH}");
        let (state, verifier) = (secret(), secret());
        let challenge = URL_SAFE_NO_PAD.encode(hash(&verifier));
        let mut url = url::Url::parse(page).map_err(std::io::Error::other)?;
        url.query_pairs_mut()
            .append_pair("client", client)
            .append_pair("client_id", client_id)
            .append_pair("redirect_uri", &redirect)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("state", &state);
        Ok(Waiting {
            listener,
            url: url.into(),
            redirect,
            host,
            state,
            verifier,
        })
    }

    /// The browser's one answer, or `None` after `time`. Any program on this computer can call the port: a request
    /// that is not the answer to this sign-in is refused, and the true one can still come.
    pub fn answer(self, time: Duration) -> Option<Answer> {
        let deadline = Instant::now() + time;
        while Instant::now() < deadline {
            let Ok((mut tab, _)) = self.listener.accept() else {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            match read_head(&mut tab).as_deref().map(|head| self.code_in(head)) {
                Some(Ok(code)) => {
                    let body = json!({
                        "grant_type": "authorization_code",
                        "code": code,
                        "code_verifier": self.verifier,
                        "redirect_uri": self.redirect,
                    });
                    return Some(Answer { body, tab });
                }
                Some(Err(status)) => {
                    let _ = write!(
                        tab,
                        "HTTP/1.1 {status}\r\ncache-control: no-store\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                    );
                }
                None => {}
            }
        }
        None
    }

    /// The code in a request's head, or the status that refuses it. The name in `Host` counts too: a website that
    /// points its own name at this computer is not the browser's answer.
    fn code_in(&self, head: &str) -> Result<String, &'static str> {
        const NOT_FOUND: &str = "404 Not Found";
        const REFUSED: &str = "400 Bad Request";
        let mut lines = head.split("\r\n");
        let mut words = lines.next().unwrap_or_default().split(' ');
        let (method, target) = (words.next(), words.next().unwrap_or_default());
        let named = lines
            .filter_map(|line| line.split_once(':'))
            .any(|(name, value)| name.eq_ignore_ascii_case("host") && value.trim() == self.host);
        let query = target.strip_prefix(PATH).and_then(|rest| rest.strip_prefix('?'));
        let (Some("GET"), true, Some(query)) = (method, named, query) else {
            return Err(NOT_FOUND);
        };
        let value = |wanted: &str| {
            url::form_urlencoded::parse(query.as_bytes())
                .find(|(name, _)| name == wanted)
                .map(|(_, value)| value.into_owned())
                .unwrap_or_default()
        };
        // Compared as hashes, so the time it takes says nothing about the state.
        let code = value("code");
        if code.is_empty() || hash(&value("state")) != hash(&self.state) {
            return Err(REFUSED);
        }
        Ok(code)
    }
}

/// A request up to its empty line. `None` when it is too long, too slow or not text.
fn read_head(tab: &mut TcpStream) -> Option<String> {
    // Accepted from a listener that does not block; on some systems the connection takes that over.
    tab.set_nonblocking(false).ok()?;
    let deadline = Instant::now() + REQUEST_TIME;
    let mut head = Vec::new();
    let mut part = [0u8; 1024];
    while !head.windows(4).any(|end| end == b"\r\n\r\n") {
        let left = deadline
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())?;
        tab.set_read_timeout(Some(left)).ok()?;
        match tab.read(&mut part) {
            Ok(count) if count > 0 && head.len() + count <= REQUEST_BYTES => head.extend_from_slice(&part[..count]),
            _ => return None,
        }
    }
    String::from_utf8(head).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(names: &[&str]) -> HashMap<String, String> {
        names.iter().map(|name| (name.to_string(), "1".to_string())).collect()
    }

    #[test]
    fn a_browser_is_here_only_on_a_computer_with_a_screen_and_not_over_ssh() {
        assert!(browser_is_here(&env(&[]), "macos"));
        assert!(browser_is_here(&env(&[]), "windows"));
        assert!(browser_is_here(&env(&["DISPLAY"]), "linux"));
        assert!(browser_is_here(&env(&["WAYLAND_DISPLAY"]), "linux"));
        assert!(!browser_is_here(&env(&[]), "linux"));
        assert!(!browser_is_here(&env(&["SSH_CONNECTION"]), "macos"));
        assert!(!browser_is_here(&env(&["DISPLAY", "SSH_TTY"]), "linux"));
    }

    #[test]
    fn only_a_gateway_that_says_so_has_the_page() {
        let gateway = "https://api.nexus.test";
        let about =
            |authorize: &str, path: &str| json!({ "cliSignIn": { "authorize": authorize, "redirectPath": path } });
        assert_eq!(
            page(&about("/authorize", PATH), gateway).as_deref(),
            Some("https://api.nexus.test/authorize")
        );
        assert_eq!(page(&json!({ "name": "Nexus Gateway" }), gateway), None);
        assert_eq!(
            page(
                &json!({ "desktopSignIn": { "authorize": "/authorize", "redirectPath": PATH } }),
                gateway
            ),
            None
        );
        assert_eq!(page(&about("/authorize", "/other"), gateway), None);
        for elsewhere in [
            "//evil.test",
            "@evil.test/x",
            ".evil.test/x",
            "https://evil.test",
            "/a?b=c",
        ] {
            assert_eq!(page(&about(elsewhere, PATH), gateway), None, "{elsewhere}");
        }
    }

    fn call(host: &str, target: &str, named: &str) -> String {
        let mut stream = TcpStream::connect(host).expect("connect");
        write!(stream, "GET {target} HTTP/1.1\r\nHost: {named}\r\n\r\n").expect("send");
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        answer.lines().next().unwrap_or_default().to_string()
    }

    #[test]
    fn it_takes_its_own_answer_only_and_sends_the_tab_on() {
        let waiting =
            Waiting::start("https://api.nexus.test/authorize", "nexus CLI on laptop", "nxc_cli").expect("listen");
        let asked: HashMap<String, String> = url::Url::parse(&waiting.url)
            .expect("url")
            .query_pairs()
            .into_owned()
            .collect();
        assert_eq!(asked["client_id"], "nxc_cli");
        assert_eq!(asked["code_challenge_method"], "S256");
        assert_eq!(asked["code_challenge"], URL_SAFE_NO_PAD.encode(hash(&waiting.verifier)));
        assert!(!waiting.url.contains(&waiting.verifier), "the verifier stays here");
        let (host, state, redirect) = (waiting.host.clone(), waiting.state.clone(), waiting.redirect.clone());
        assert_eq!(asked["redirect_uri"], redirect);
        let browser = std::thread::spawn(move || {
            let right = format!("{PATH}?code=nxa_1&state={state}");
            assert_eq!(
                call(&host, &format!("{PATH}?code=nxa_9&state=guess"), &host),
                "HTTP/1.1 400 Bad Request"
            );
            assert_eq!(
                call(&host, &format!("{PATH}?state={state}"), &host),
                "HTTP/1.1 400 Bad Request"
            );
            assert_eq!(call(&host, "/", &host), "HTTP/1.1 404 Not Found");
            assert_eq!(call(&host, &right, "evil.test"), "HTTP/1.1 404 Not Found");
            call(&host, &right, &host)
        });
        let answer = waiting.answer(Duration::from_secs(20)).expect("the answer");
        assert_eq!(answer.body["code"], "nxa_1");
        assert_eq!(answer.body["redirect_uri"], redirect);
        assert_eq!(answer.body["grant_type"], "authorization_code");
        answer.end("https://nexus.test/app/device/authorize/done?app=cli");
        assert_eq!(browser.join().expect("browser"), "HTTP/1.1 303 See Other");
    }

    #[test]
    fn it_stops_waiting() {
        let waiting = Waiting::start("https://api.nexus.test/authorize", "nexus CLI", "nxc_cli").expect("listen");
        assert!(waiting.answer(Duration::from_millis(1)).is_none());
    }
}
