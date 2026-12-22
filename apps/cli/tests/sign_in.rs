//! Signing in registers this computer as one of the person's devices: under Gateway's device trust
//! (`GET /v1/devices` answers `trust: "gateway"`), and under approvals when it is the person's first device. Session
//! sync, phone control and Remote control are removed, so a sign-in says nothing about them, and their `nexus devices`
//! commands only say so.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use nexus_cli::{Capture, Captured, Context, run_cli};
use nexus_client::e2e::{self, DeviceKey};
use serde_json::{Value, json};

/// A Gateway with one person's devices, under `trust`.
struct Fake {
    trust: Mutex<&'static str>,
    devices: Mutex<Vec<Value>>,
    /// Each request's method, path and JSON body.
    seen: Mutex<Vec<(String, String, Value)>>,
    /// `GET /v1/devices` is refused.
    refuse_devices: bool,
}

impl Fake {
    fn new(trust: &'static str) -> Arc<Fake> {
        Arc::new(Fake {
            trust: Mutex::new(trust),
            devices: Mutex::default(),
            seen: Mutex::default(),
            refuse_devices: false,
        })
    }

    fn registrations(&self) -> usize {
        self.seen
            .lock()
            .expect("seen")
            .iter()
            .filter(|(method, path, _)| method == "POST" && path == "/v1/devices")
            .count()
    }

    fn answer(&self, method: &str, path: &str, body: &Value) -> (u16, Value) {
        let trust = *self.trust.lock().expect("trust");
        match (method, path) {
            ("POST", "/v1/auth/device") => (
                200,
                json!({ "user_code": "ABCD-EFGH", "device_code": "dc_1", "interval": 0, "expires_in": 60 }),
            ),
            ("POST", "/v1/auth/token") => (
                200,
                json!({
                    "access_token": "nxc_person",
                    "tenant": { "id": "ten_acme", "slug": "acme", "name": "Acme" },
                    "user": { "id": "user_ada", "email": "ada@example.com" },
                    "role": "owner",
                }),
            ),
            ("GET", "/v1/auth/whoami") => (
                200,
                json!({ "kind": "person", "userId": "user_ada", "tenantId": "ten_acme" }),
            ),
            ("GET", "/v1/devices") if self.refuse_devices => (
                403,
                json!({ "error": { "message": "devices are unavailable", "type": "permission_error" } }),
            ),
            ("GET", "/v1/devices") => (
                200,
                json!({ "trust": trust, "devices": *self.devices.lock().expect("devices") }),
            ),
            ("POST", "/v1/devices") => {
                // Gateway trusts a device at once under its own trust, and under approvals the person's first one;
                // any other waits.
                let mut devices = self.devices.lock().expect("devices");
                let first = !devices.iter().any(|device| device["state"] == "trusted");
                let state = if trust == "gateway" || first {
                    "trusted"
                } else {
                    "pending"
                };
                let at = devices
                    .iter()
                    .position(|device| device["encryptionKey"] == body["encryptionKey"]);
                let device = json!({
                    "id": format!("dev_{}", at.unwrap_or(devices.len())),
                    "name": body["name"],
                    "encryptionKey": body["encryptionKey"],
                    "signingKey": body["signingKey"],
                    "state": state,
                    "createdAt": time::OffsetDateTime::now_utc()
                        .format(&time::format_description::well_known::Rfc3339)
                        .expect("time"),
                });
                match at {
                    Some(at) => devices[at] = device.clone(),
                    None => devices.push(device.clone()),
                }
                (201, device)
            }
            _ => (
                404,
                json!({ "error": { "message": "no such endpoint", "type": "not_found" } }),
            ),
        }
    }
}

fn serve(fake: Arc<Fake>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            let mut words = line.split_whitespace();
            let method = words.next().unwrap_or_default().to_string();
            let path = words.next().unwrap_or_default().to_string();
            let mut length = 0;
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).is_err() {
                    break;
                }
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
            let _ = reader.read_exact(&mut body);
            let body = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let (status, answer) = fake.answer(&method, &path, &body);
            fake.seen.lock().expect("seen").push((method, path, body));
            let answer = answer.to_string();
            let mut stream = stream;
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}",
                answer.len()
            );
        }
    });
    url
}

/// A folder of the CLI's own: its config, device key file and session sync stores.
struct Home(PathBuf);

impl Home {
    fn new() -> Home {
        let dir = std::env::temp_dir().join(format!("nexus-sign-in-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("dir");
        Home(dir)
    }

    fn signed_in(url: &str) -> Home {
        let home = Home::new();
        std::fs::write(
            home.0.join("config.json"),
            json!({ "url": url, "apiKey": "nxc_person", "kind": "cli" }).to_string(),
        )
        .expect("config");
        home
    }

    fn context(&self, captured: &Rc<Captured>) -> Context {
        Context {
            config_path: self.0.join("config.json"),
            io: Box::new(Capture(captured.clone())),
            color: false,
            // The key stays in the folder, never the person's keychain.
            env: HashMap::from([("NEXUS_DEVICE_KEY_STORE".to_string(), "file".to_string())]),
            poll_ms: Some(0),
            hostname: Some("laptop".into()),
            cwd: self.0.clone(),
            interactive: false,
            exe_path: None,
            columns: None,
            picker: false,
        }
    }

    /// One `nexus` command: its exit code, stdout and stderr.
    fn nexus(&self, argv: &[&str]) -> (i32, String, String) {
        let captured = Rc::new(Captured::default());
        let ctx = self.context(&captured);
        let argv: Vec<String> = argv.iter().map(|arg| arg.to_string()).collect();
        let code = run_cli(&argv, &ctx);
        let out = captured.out.borrow().join("\n");
        let err = captured.err.borrow().join("\n");
        (code, out, err)
    }

    fn json(&self, argv: &[&str]) -> Value {
        // The messages name the command only, not what it returned: a command's output can hold account details.
        let (code, out, _) = self.nexus(argv);
        assert!(code == 0 || code == 1, "{argv:?} did not exit 0 or 1");
        serde_json::from_str(&out).unwrap_or_else(|_| panic!("{argv:?} printed no JSON"))
    }

    fn has_key(&self) -> bool {
        self.0.join("device-keys.json").exists()
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn login(home: &Home, url: &str) -> (i32, String, String) {
    home.nexus(&["auth", "login", "--url", url, "--no-browser"])
}

/// What a sign-in must not mention now that sync, pairing and Remote control are removed.
fn says_nothing_about_sync(out: &str) {
    for gone in [
        "nexus devices pair",
        "nexus devices trust",
        "nexus devices serve",
        "Remote control",
        "session sync",
    ] {
        assert!(!out.contains(gone), "{gone}: {out}");
    }
}

#[test]
fn under_gateway_trust_signing_in_registers_this_computer_once() {
    let fake = Fake::new("gateway");
    let url = serve(fake.clone());
    let home = Home::new();
    let (code, out, err) = login(&home, &url);
    assert_eq!(code, 0, "{out} {err}");
    assert!(out.contains("Signed in to acme"), "{out}");
    says_nothing_about_sync(&out);
    assert!(!home.path().join("Library/LaunchAgents").exists());
    assert!(!home.path().join(".config/systemd").exists());
    assert_eq!(fake.registrations(), 1);
    assert!(home.has_key());
    let registered = fake.devices.lock().expect("devices")[0].clone();
    assert_eq!(registered["name"], "nexus CLI on laptop");
    assert_eq!(registered["state"], "trusted");
    // Signing in again registers nothing new.
    let (code, out, _) = login(&home, &url);
    assert_eq!(code, 0);
    says_nothing_about_sync(&out);
    assert_eq!(fake.registrations(), 1);
}

/// Another of the person's devices, in `state`, that Gateway lists.
fn another_device(fake: &Fake, state: &str) {
    let key = DeviceKey::generate();
    fake.devices.lock().expect("devices").push(json!({
        "id": "dev_phone",
        "name": "Phone",
        "encryptionKey": e2e::b64u(&key.encryption_key()),
        "signingKey": e2e::b64u(&key.signing_key()),
        "state": state,
        "createdAt": "2026-11-20T10:00:00Z",
    }));
}

#[test]
fn under_approvals_signing_in_registers_the_first_device() {
    let fake = Fake::new("approvals");
    let url = serve(fake.clone());
    let home = Home::new();
    let (code, out, err) = login(&home, &url);
    assert_eq!(code, 0, "{out} {err}");
    says_nothing_about_sync(&out);
    assert_eq!(fake.registrations(), 1);
    assert!(home.has_key());
    let registered = fake.devices.lock().expect("devices")[0].clone();
    assert_eq!(registered["name"], "nexus CLI on laptop");
    assert_eq!(registered["state"], "trusted");
    // Signing in again registers nothing: this computer is trusted now, so it is not a first device.
    let (code, out, _) = home.nexus(&["auth", "login", "--url", &url, "--no-browser", "--json"]);
    assert_eq!(code, 0);
    let answer: Value = serde_json::from_str(&out).expect("json");
    assert_eq!(answer["thisComputer"], "approvals");
    assert_eq!(fake.registrations(), 1);
}

#[test]
fn under_approvals_signing_in_registers_nothing_when_another_device_is_trusted_or_revoked() {
    for state in ["trusted", "revoked"] {
        let fake = Fake::new("approvals");
        another_device(&fake, state);
        let url = serve(fake.clone());
        let home = Home::new();
        let (code, out, err) = login(&home, &url);
        assert_eq!(code, 0, "{out} {err}");
        says_nothing_about_sync(&out);
        assert_eq!(fake.registrations(), 0, "{state}");
        assert!(!home.has_key(), "{state}: the keychain is not touched");
    }
}

#[test]
fn a_failed_registration_never_fails_the_sign_in() {
    let fake = Arc::new(Fake {
        refuse_devices: true,
        ..Arc::into_inner(Fake::new("gateway")).expect("fake")
    });
    let url = serve(fake.clone());
    let home = Home::new();
    let (code, out, err) = login(&home, &url);
    assert_eq!(code, 0, "{out} {err}");
    says_nothing_about_sync(&out);
    let (code, out, _) = home.nexus(&["auth", "login", "--url", &url, "--no-browser", "--json"]);
    assert_eq!(code, 0);
    let answer: Value = serde_json::from_str(&out).expect("json");
    assert_eq!(answer["thisComputer"], "failed");
}

#[test]
fn the_removed_device_commands_say_so_in_one_line_and_ask_gateway_nothing() {
    let fake = Fake::new("gateway");
    let url = serve(fake.clone());
    let home = Home::signed_in(&url);
    for command in [
        "pair", "org-key", "reset", "recover", "control", "trust", "serve", "phone", "folders",
    ] {
        let (code, out, err) = home.nexus(&["devices", command]);
        assert_eq!(code, 0, "{command}: {err}");
        assert_eq!(out, nexus_workbench::session_sync::REMOVED, "{command}");
        assert_eq!(err, "", "{command}");
        let answer = home.json(&["devices", command, "--json"]);
        assert_eq!(answer["removed"], true, "{command}");
        // Signed out as well: a login item that still starts `serve` must not fail and restart.
        let (code, out, err) = Home::new().nexus(&["devices", command]);
        assert_eq!(
            (code, out.as_str()),
            (0, nexus_workbench::session_sync::REMOVED),
            "{command}: {err}"
        );
    }
    assert!(fake.seen.lock().expect("seen").is_empty(), "Gateway was asked");
}

/// The login item outlives the command it starts, so it can still be removed. Here none is installed, so nothing stops.
#[test]
#[cfg(unix)]
fn the_login_item_of_the_removed_serve_can_still_be_uninstalled() {
    let home = Home::new();
    let uninstall = |more: &[&str]| {
        let captured = Rc::new(Captured::default());
        let mut ctx = home.context(&captured);
        ctx.env.insert("HOME".into(), home.0.display().to_string());
        let argv: Vec<String> = ["devices", "serve", "--uninstall"]
            .iter()
            .chain(more)
            .map(|arg| arg.to_string())
            .collect();
        assert_eq!(run_cli(&argv, &ctx), 0);
        captured.out.borrow().join("\n")
    };
    let out = uninstall(&[]);
    assert!(out.contains("was not installed"), "{out}");
    let answer: Value = serde_json::from_str(&uninstall(&["--json"])).expect("json");
    assert_eq!(
        (&answer["installed"], &answer["removed"]),
        (&json!(false), &json!(false))
    );
    assert!(
        answer["path"]
            .as_str()
            .expect("path")
            .starts_with(&home.0.display().to_string())
    );
}
