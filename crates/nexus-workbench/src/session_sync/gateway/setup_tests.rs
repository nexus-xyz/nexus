//! An app whose engine holds the key store sets this computer up through the engine (`DeviceSetup`): it confirms the
//! approver by its code, carries a confirmation from another app's store on this computer, opts in to Gateway's trust,
//! and approves a device by the code that device shows.
use super::*;
use crate::session_sync::device_setup::{ApproverState, DeviceSetup, Trust};
use crate::session_sync::keystore::KeyStore;
use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::{Request, Response, body::Incoming, server::conn::http1, service::service_fn};
use hyper_util::rt::TokioIo;
use nexus_client::{Client, ClientOptions};
use std::convert::Infallible;
use std::sync::Mutex;

/// A Gateway that answers who the person is, lists `devices`, and keeps the approvals it is sent.
#[derive(Default)]
struct Listing {
    devices: Mutex<Value>,
    approvals: Mutex<Vec<(String, Value)>>,
}

impl Listing {
    fn answer(&self, method: &str, path: &str, body: &[u8]) -> Response<Full<Bytes>> {
        let (status, answer) = match (method, path) {
            ("GET", "/v1/auth/whoami") => (200, json!({ "kind": "person", "userId": "ada", "tenantId": "acme" })),
            ("GET", "/v1/devices") => (200, self.devices.lock().expect("devices").clone()),
            ("POST", path) if path.starts_with("/v1/devices/") && path.ends_with("/approve") => {
                let body = serde_json::from_slice(body).unwrap_or(Value::Null);
                self.approvals.lock().expect("approvals").push((path.to_string(), body));
                (200, json!({}))
            }
            _ => (404, json!({ "code": "not_found" })),
        };
        Response::builder()
            .status(status)
            .header("content-type", "application/json")
            .body(Full::new(Bytes::from(answer.to_string())))
            .expect("response")
    }
}

struct Fixture {
    backend: GatewayBackend,
    listing: Arc<Listing>,
    root: std::path::PathBuf,
    server: tokio::task::JoinHandle<()>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.server.abort();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

const OWNER: &str = "ada";

impl Fixture {
    async fn new(device: DeviceKey, devices: Value) -> Fixture {
        let listing = Arc::new(Listing {
            devices: Mutex::new(devices),
            ..Listing::default()
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("listener");
        let url = format!("http://{}", listener.local_addr().expect("address"));
        let serving = listing.clone();
        let server = nexus_task::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let serving = serving.clone();
                nexus_task::spawn(async move {
                    let service = service_fn(move |request: Request<Incoming>| {
                        let serving = serving.clone();
                        async move {
                            let (parts, body) = request.into_parts();
                            let body = body.collect().await.map(|body| body.to_bytes()).unwrap_or_default();
                            Ok::<_, Infallible>(serving.answer(parts.method.as_str(), parts.uri.path(), &body))
                        }
                    });
                    if let Err(error) = http1::Builder::new()
                        .serve_connection(TokioIo::new(stream), service)
                        .await
                    {
                        eprintln!("test gateway: {error}");
                    }
                });
            }
        });
        let root = std::env::temp_dir().join(format!("nexus-device-setup-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("folder");
        let keys = Arc::new(KeyStore::open(&root.join("engine-keys.sqlite3")).expect("keys"));
        let backend = GatewayBackend::connect(
            Client::new(ClientOptions::new(&url)),
            "scope".into(),
            device,
            keys,
            true,
        )
        .await
        .expect("backend");
        Fixture {
            backend,
            listing,
            root,
            server,
        }
    }

    /// The key store of another app on this computer, at its usual file name.
    fn other_store(&self) -> (std::path::PathBuf, KeyStore) {
        let folder = self.root.join("older-app");
        let path = folder.join(crate::session_sync::slot::KEYS_FILE);
        let store = KeyStore::open(&path).expect("other store");
        (path, store)
    }
}

/// A device row; `approver` signs it as Gateway lists an approval.
fn row(id: &str, key: &DeviceKey, state: &str, approver: Option<(&str, &DeviceKey)>) -> Value {
    let signature = approver.map(|(_, by)| {
        let message = e2e::approval_message(id, &key.encryption_key(), &key.signing_key()).expect("message");
        e2e::b64u(&by.sign(&message))
    });
    json!({
        "id": id, "kind": "device", "state": state, "name": format!("Device {id}"),
        "encryptionKey": e2e::b64u(&key.encryption_key()), "signingKey": e2e::b64u(&key.signing_key()),
        "approvedBy": approver.map(|(by, _)| by), "approvalSignature": signature,
        "createdAt": "2026-12-01T00:00:00Z",
    })
}

fn holder(id: &str, key: &DeviceKey) -> Holder {
    Holder {
        id: id.into(),
        keys: Keys {
            encryption: key.encryption_key(),
            signing: Some(key.signing_key()),
        },
    }
}

fn owner_of(fixture: &Fixture) -> String {
    super::super::approver::owner(fixture.backend.client.base(), OWNER)
}

#[tokio::test]
async fn the_person_confirms_the_approver_by_its_code_and_the_computer_verifies() {
    let (mac, phone) = (DeviceKey::generate(), DeviceKey::generate());
    let devices = json!({ "devices": [row("dev_phone", &phone, "trusted", None), row("dev_mac", &mac, "trusted", Some(("dev_phone", &phone)))] });
    let fixture = Fixture::new(mac, devices).await;
    let standing = fixture.backend.standing().await.expect("standing");
    let ApproverState::Unconfirmed(shown) = standing.approver else {
        panic!("waits for the person: {standing:?}");
    };
    assert_eq!(shown.id, "dev_phone");
    assert_eq!(shown.code, e2e::short_code(&phone.fingerprint()));
    assert_eq!(
        (standing.offered, standing.followed),
        (Trust::Approvals, Trust::Approvals)
    );
    assert!(
        fixture.backend.directory().await.is_err(),
        "nothing verifies before the yes"
    );
    // Only the approver Gateway lists can be confirmed.
    assert!(fixture.backend.confirm_approver("dev_other").await.is_err());
    fixture.backend.confirm_approver("dev_phone").await.expect("confirmed");
    assert!(matches!(
        fixture.backend.standing().await.expect("standing").approver,
        ApproverState::Confirmed(_)
    ));
    assert_eq!(fixture.backend.directory().await.expect("verifies").me.id, "dev_mac");
}

#[tokio::test]
async fn a_confirmation_comes_over_from_the_other_app_only_for_this_person_device_and_approver() {
    let (mac, phone, other) = (DeviceKey::generate(), DeviceKey::generate(), DeviceKey::generate());
    let devices = json!({ "devices": [
        row("dev_phone", &phone, "trusted", None),
        row("dev_other", &other, "trusted", None),
        row("dev_mac", &mac, "trusted", Some(("dev_phone", &phone))),
    ]});
    let fixture = Fixture::new(mac, devices).await;
    let owner = owner_of(&fixture);
    let (path, theirs) = fixture.other_store();
    // Not carried: another person's, another device's, and another approver's confirmations.
    theirs
        .confirm_approver("https://elsewhere|ada", "dev_mac", &holder("dev_phone", &phone))
        .expect("another person's");
    theirs
        .confirm_approver(&owner, "dev_tablet", &holder("dev_phone", &phone))
        .expect("another device's");
    theirs
        .confirm_approver(&owner, "dev_mac", &holder("dev_other", &other))
        .expect("another approver");
    assert_eq!(fixture.backend.carry_approver(&path).await.expect("read"), None);
    assert!(matches!(
        fixture.backend.standing().await.expect("standing").approver,
        ApproverState::Unconfirmed(_)
    ));
    // A file of another name is never read.
    let renamed = path.with_file_name("other.sqlite3");
    std::fs::copy(&path, &renamed).expect("copy");
    assert_eq!(fixture.backend.carry_approver(&renamed).await.expect("read"), None);
    // The person's confirmation of this device's listed approver, in the other app.
    theirs
        .confirm_approver(&owner, "dev_mac", &holder("dev_phone", &phone))
        .expect("the same confirmation");
    let carried = fixture.backend.carry_approver(&path).await.expect("carried");
    assert_eq!(carried.map(|shown| shown.id).as_deref(), Some("dev_phone"));
    assert_eq!(fixture.backend.directory().await.expect("verifies").me.id, "dev_mac");
    // Only the anchor came over: nothing else of the other store, and the other store is unchanged.
    let ours = fixture.backend.keys.memory(&owner).expect("memory");
    assert_eq!(ours.anchors.len(), 1);
    assert!(
        fixture
            .backend
            .keys
            .memory("https://elsewhere|ada")
            .expect("memory")
            .anchors
            .is_empty()
    );
    assert_eq!(
        theirs.memory(&owner).expect("theirs").anchors.get("dev_mac"),
        Some(&holder("dev_phone", &phone))
    );
    // Confirmed already: nothing more to carry.
    assert_eq!(fixture.backend.carry_approver(&path).await.expect("read"), None);
}

#[tokio::test]
async fn gateway_trust_needs_the_offer_and_the_person_s_opt_in() {
    let (mac, phone) = (DeviceKey::generate(), DeviceKey::generate());
    let devices =
        json!({ "devices": [row("dev_phone", &phone, "trusted", None), row("dev_mac", &mac, "trusted", None)] });
    let mut offered = devices.clone();
    offered["trust"] = json!("gateway");
    let fixture = Fixture::new(mac, devices).await;
    assert!(fixture.backend.trust_gateway().await.is_err(), "not offered");
    *fixture.listing.devices.lock().expect("devices") = offered;
    let standing = fixture.backend.standing().await.expect("standing");
    assert_eq!(
        (standing.offered, standing.followed),
        (Trust::Gateway, Trust::Approvals)
    );
    fixture.backend.trust_gateway().await.expect("opted in");
    let standing = fixture.backend.standing().await.expect("standing");
    assert_eq!((standing.offered, standing.followed), (Trust::Gateway, Trust::Gateway));
}

#[tokio::test]
async fn a_device_is_approved_only_by_the_code_it_shows() {
    let (mac, phone) = (DeviceKey::generate(), DeviceKey::generate());
    let devices =
        json!({ "devices": [row("dev_mac", &mac, "trusted", None), row("dev_phone", &phone, "pending", None)] });
    let (mac_signing, mac_code) = (mac.signing_key(), e2e::short_code(&mac.fingerprint()));
    let fixture = Fixture::new(mac, devices).await;
    let code = e2e::short_code(&phone.fingerprint());
    assert!(fixture.backend.pending("AAAAAAAAAAAAAAAA").await.is_err());
    assert!(fixture.backend.pending("ABCD").await.is_err(), "not a code");
    assert!(
        fixture.backend.pending(&mac_code).await.is_err(),
        "a trusted device waits for nothing"
    );
    let typed = format!("{} {}", code[..8].to_lowercase(), &code[8..]);
    let pending = fixture.backend.pending(&typed).await.expect("found");
    assert_eq!(pending.device.id, "dev_phone");
    assert_eq!(pending.name, "Device dev_phone");
    fixture.backend.approve(&pending, Vec::new()).await.expect("approved");
    let approvals = fixture.listing.approvals.lock().expect("approvals").clone();
    let [(path, body)] = approvals.as_slice() else {
        panic!("one approval: {approvals:?}");
    };
    assert_eq!(path, "/v1/devices/dev_phone/approve");
    assert_eq!(body["approverDeviceId"], "dev_mac");
    let message = e2e::approval_message("dev_phone", &phone.encryption_key(), &phone.signing_key()).expect("message");
    let signature = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(body["signature"].as_str().expect("signature"))
        .expect("base64url");
    assert!(
        e2e::verify(&mac_signing, &message, &signature),
        "signed by this computer"
    );
}
