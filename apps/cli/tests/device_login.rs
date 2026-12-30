//! `nexus auth login`'s device sign-in names the CLI's OAuth client: `POST /v1/auth/device` carries
//! `client_id: nxc_cli`. On a Gateway that has it, the browser on this computer answers instead, with no code. While the operator pauses sign-in (503 `cutover_paused`), it says how long to wait.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use nexus_cli::{Capture, Captured, Context, run_cli};
use serde_json::{Value, json};

const STOP_HERE: (&str, &str, &str) = (
    "400 Bad Request",
    "",
    r#"{"error":{"message":"stop here","code":"invalid_request"}}"#,
);

/// Each request's path and JSON body, in arrival order.
type Seen = Arc<Mutex<Vec<(String, Value)>>>;

/// A Gateway that keeps each request's path and JSON body, and refuses each with `refusal` (status line, extra
/// headers, body).
fn gateway(refusal: (&'static str, &'static str, &'static str)) -> (String, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let kept = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            reader.read_line(&mut line).expect("request line");
            let path = line.split_whitespace().nth(1).unwrap_or_default().to_string();
            let mut length = 0;
            loop {
                let mut header = String::new();
                reader.read_line(&mut header).expect("header");
                let header = header.trim();
                if header.is_empty() {
                    break;
                }
                if let Some((name, value)) = header.split_once(':')
                    && name.eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).expect("body");
            kept.lock()
                .expect("seen")
                .push((path, serde_json::from_slice(&body).unwrap_or(Value::Null)));
            let (status, extra, answer) = refusal;
            let mut stream = stream;
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n{extra}\r\n{answer}",
                answer.len()
            );
        }
    });
    (url, seen)
}

fn context(dir: &std::path::Path, captured: &std::rc::Rc<Captured>) -> Context {
    Context {
        config_path: dir.join("config.json"),
        io: Box::new(Capture(captured.clone())),
        color: false,
        env: HashMap::new(),
        poll_ms: Some(0),
        hostname: Some("laptop".into()),
        cwd: dir.to_path_buf(),
        interactive: false,
        exe_path: None,
        columns: None,
        picker: false,
    }
}

#[test]
fn device_login_sends_the_cli_client_id() {
    let dir = std::env::temp_dir().join(format!("nexus-device-login-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("dir");
    let (url, seen) = gateway(STOP_HERE);
    let ctx = context(&dir, &std::rc::Rc::new(Captured::default()));
    let argv: Vec<String> = ["auth", "login", "--url", url.as_str(), "--no-browser"]
        .map(String::from)
        .to_vec();
    assert_ne!(run_cli(&argv, &ctx), 0);
    let starts: Vec<Value> = seen
        .lock()
        .expect("seen")
        .iter()
        .filter(|(path, _)| path == "/v1/auth/device")
        .map(|(_, body)| body.clone())
        .collect();
    assert_eq!(
        starts,
        [json!({ "client": "nexus CLI on laptop", "client_id": "nxc_cli" })]
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_paused_sign_in_says_how_long_to_wait_and_asks_once() {
    let dir = std::env::temp_dir().join(format!("nexus-device-login-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("dir");
    let (url, seen) = gateway((
        "503 Service Unavailable",
        "Retry-After: 600\r\n",
        r#"{"error":{"message":"sign-in is paused","type":"server_error","code":"cutover_paused"}}"#,
    ));
    let captured = std::rc::Rc::new(Captured::default());
    let ctx = context(&dir, &captured);
    let argv: Vec<String> = ["auth", "login", "--url", url.as_str(), "--no-browser"]
        .map(String::from)
        .to_vec();
    assert_eq!(run_cli(&argv, &ctx), 1);
    let printed = format!("{:?}{:?}", captured.out.borrow(), captured.err.borrow());
    assert!(
        printed.contains("Sign-in is paused for maintenance; try again in 10 minutes."),
        "{printed}"
    );
    assert_eq!(seen.lock().expect("seen").len(), 1, "asked once, not retried");
    std::fs::remove_dir_all(&dir).ok();
}

/// The browser of a run that opens its sign-in page: it answers the address in the link, as Nexus UI does.
#[derive(Clone)]
struct Browser(
    std::rc::Rc<Captured>,
    Arc<Mutex<Option<std::thread::JoinHandle<String>>>>,
);

impl nexus_cli::Io for Browser {
    fn out(&self, line: &str) {
        Capture(self.0.clone()).out(line);
    }
    fn err(&self, line: &str) {
        Capture(self.0.clone()).err(line);
    }
    fn write(&self, text: &str) -> bool {
        Capture(self.0.clone()).write(text)
    }
    fn progress(&self, _: Option<&str>) {}
    fn read_stdin(&self) -> String {
        String::new()
    }
    fn read_line(&self) -> Option<String> {
        None
    }
    fn open_url(&self, link: &str) -> bool {
        let asked: HashMap<String, String> = url::Url::parse(link)
            .expect("link")
            .query_pairs()
            .into_owned()
            .collect();
        self.0.opened.borrow_mut().push(link.to_string());
        // The page of a code answers nobody on this computer.
        let Some(back) = asked.get("redirect_uri") else {
            return true;
        };
        let back = url::Url::parse(back).expect("redirect");
        let request = format!(
            "GET {}?code=nxa_1&state={} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n",
            back.path(),
            asked["state"],
            back.port().expect("port")
        );
        let to = format!("127.0.0.1:{}", back.port().expect("port"));
        *self.1.lock().expect("tab") = Some(std::thread::spawn(move || {
            let mut stream = std::net::TcpStream::connect(to).expect("connect");
            stream.write_all(request.as_bytes()).expect("send");
            let mut answer = String::new();
            let _ = stream.read_to_string(&mut answer);
            answer
        }));
        true
    }
    fn edit(&self, _: &[String], _: &std::path::Path) -> std::io::Result<i32> {
        Ok(0)
    }
}

/// Runs `nexus auth login` with a browser here, on a Gateway that gives each request `answer`: the exit code, the
/// paths and bodies that Gateway saw, what the browser's tab got, and what was printed.
fn login_in_browser(env: &[(&str, &str)], answer: &'static str) -> (i32, Vec<(String, Value)>, Option<String>, String) {
    let dir = std::env::temp_dir().join(format!("nexus-browser-login-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("dir");
    let (url, seen) = gateway(("200 OK", "", answer));
    let captured = std::rc::Rc::new(Captured::default());
    let tab = Arc::new(Mutex::new(None));
    let mut ctx = context(&dir, &captured);
    ctx.io = Box::new(Browser(captured.clone(), tab.clone()));
    ctx.env = env
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();
    let argv: Vec<String> = ["auth", "login", "--url", url.as_str()].map(String::from).to_vec();
    let code = run_cli(&argv, &ctx);
    let tab = tab.lock().expect("tab").take().map(|tab| tab.join().expect("browser"));
    let printed = captured.out.borrow().join("\n");
    let seen = seen.lock().expect("seen").clone();
    std::fs::remove_dir_all(&dir).ok();
    (code, seen, tab, printed)
}

/// One answer for every route: what `GET /` says, and a grant.
const WITH_BROWSER: &str = r#"{"cliSignIn":{"authorize":"/authorize","redirectPath":"/auth/callback"},"access_token":"nxc_person","tenant":{"id":"ten_acme","slug":"acme","name":"Acme"},"user":{"id":"user_ada","email":"ada@example.com"},"role":"owner"}"#;

#[test]
fn a_browser_on_this_computer_signs_in_with_no_code() {
    let (code, seen, tab, printed) = login_in_browser(&[("DISPLAY", ":0")], WITH_BROWSER);
    assert_eq!(code, 0, "{printed}");
    assert!(printed.contains("Signed in to acme as ada@example.com"), "{printed}");
    assert!(!printed.contains("one-time code"), "{printed}");
    assert!(
        seen.iter().all(|(path, _)| path != "/v1/auth/device"),
        "no code was asked for"
    );
    let (_, exchange) = seen
        .iter()
        .find(|(path, _)| path == "/v1/auth/token")
        .expect("the exchange");
    assert_eq!(exchange["grant_type"], "authorization_code");
    assert_eq!(exchange["code"], "nxa_1");
    assert_eq!(exchange["code_verifier"].as_str().map(str::len), Some(43));
    let tab = tab.expect("the browser opened");
    assert!(tab.starts_with("HTTP/1.1 303"), "{tab}");
    assert!(tab.contains("/device/authorize/done?app=cli\r\n"), "{tab}");
}

#[test]
fn over_ssh_or_on_an_older_gateway_the_code_stays() {
    const OLDER: &str = r#"{"name":"Nexus Gateway","user_code":"BCDF-GHJK","device_code":"nxd_1","interval":0,"expires_in":60,"access_token":"nxc_person","tenant":{"id":"ten_acme","slug":"acme"},"user":{"id":"user_ada"},"role":"owner"}"#;
    for (env, answer) in [
        (
            &[("DISPLAY", ":0"), ("SSH_CONNECTION", "10.0.0.2 1 10.0.0.1 22")][..],
            WITH_BROWSER,
        ),
        (&[("DISPLAY", ":0")][..], OLDER),
    ] {
        let (_, seen, tab, printed) = login_in_browser(env, answer);
        assert!(printed.contains("Your one-time code"), "{printed}");
        assert!(tab.is_none(), "no page that answers this computer was opened");
        assert!(seen.iter().any(|(path, _)| path == "/v1/auth/device"));
    }
}
