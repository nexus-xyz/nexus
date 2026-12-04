use super::*;
use ring::signature::{Ed25519KeyPair, KeyPair as _};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::protocol::Role as WsRole;

fn pair(seed: u8) -> (Signer, [u8; 32]) {
    let key = Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).expect("seed");
    let mut public = [0u8; 32];
    public.copy_from_slice(key.public_key().as_ref());
    let signer: Signer = Arc::new(move |message: &[u8]| {
        let mut out = [0u8; 64];
        out.copy_from_slice(key.sign(message).as_ref());
        out
    });
    (signer, public)
}

struct Phones(Vec<(String, [u8; 32])>);

impl Verifier for Phones {
    fn phone<'a>(&'a self, device: &'a str) -> BoxFuture<'a, Option<[u8; 32]>> {
        Box::pin(async move { self.0.iter().find(|(id, _)| id == device).map(|(_, key)| *key) })
    }
}

fn binding() -> Binding {
    Binding {
        gateway_origin: "https://gw.example".into(),
        tenant_id: "org".into(),
        person_id: "person".into(),
        computer_id: "computer".into(),
    }
}

fn shared() -> &'static Binding {
    static BINDING: std::sync::OnceLock<Binding> = std::sync::OnceLock::new();
    BINDING.get_or_init(binding)
}

async fn sockets() -> (
    WebSocketStream<tokio::io::DuplexStream>,
    WebSocketStream<tokio::io::DuplexStream>,
) {
    let (a, b) = tokio::io::duplex(1 << 20);
    (
        WebSocketStream::from_raw_socket(a, WsRole::Client, None).await,
        WebSocketStream::from_raw_socket(b, WsRole::Server, None).await,
    )
}

#[tokio::test]
async fn a_trusted_phone_links_and_messages_go_both_ways() {
    let (phone_sign, phone_key) = pair(1);
    let (computer_sign, computer_key) = pair(2);
    let (phone_socket, computer_socket) = sockets().await;
    let responder = Responder {
        binding: binding(),
        device: "dev_computer".into(),
        sign: computer_sign,
    };
    let phones = Phones(vec![("dev_phone".into(), phone_key)]);
    let computer = async move { accept(computer_socket, &responder, &phones).await };
    let phone = connect(
        phone_socket,
        shared(),
        "dev_phone",
        &phone_sign,
        ("dev_computer", computer_key),
    );
    let (computer, phone) = tokio::join!(computer, phone);
    let (mut computer, mut phone) = (computer.expect("computer side"), phone.expect("phone side"));
    assert_eq!(computer.device, "dev_phone");
    assert_eq!(phone.device, "dev_computer");
    let big = "x".repeat(200_000);
    phone
        .outbox
        .send(Message::Unwatch { thread_id: big.clone() })
        .await
        .expect("send");
    assert_eq!(
        computer.inbox.recv().await,
        Some(Message::Unwatch { thread_id: big }),
        "a message over one chunk joins back"
    );
    computer
        .outbox
        .send(Message::error(Some("r".into()), "nope", Some("No.")))
        .await
        .expect("send");
    assert_eq!(
        phone.inbox.recv().await,
        Some(Message::error(Some("r".into()), "nope", Some("No.")))
    );
    drop(phone.outbox);
    assert_eq!(computer.inbox.recv().await, None, "the phone closing ends the link");
}

#[tokio::test]
async fn an_unknown_phone_is_refused() {
    let (phone_sign, _) = pair(1);
    let (computer_sign, computer_key) = pair(2);
    let (phone_socket, computer_socket) = sockets().await;
    let responder = Responder {
        binding: binding(),
        device: "dev_computer".into(),
        sign: computer_sign,
    };
    let phones = Phones(vec![]);
    let computer = async move { accept(computer_socket, &responder, &phones).await };
    let phone = connect(
        phone_socket,
        shared(),
        "dev_phone",
        &phone_sign,
        ("dev_computer", computer_key),
    );
    let (computer, phone) = tokio::join!(computer, phone);
    assert_eq!(computer.err(), Some(Failure::Auth));
    let mut phone = phone.expect("the phone verified the computer");
    assert_eq!(
        phone.inbox.recv().await,
        Some(Message::error(None, "auth_failed", None))
    );
    assert_eq!(phone.inbox.recv().await, None);
}

#[tokio::test]
async fn a_phone_refuses_a_computer_with_another_key_or_another_binding() {
    let (phone_sign, phone_key) = pair(1);
    let (computer_sign, _) = pair(2);
    let (_, other_key) = pair(3);
    let (phone_socket, computer_socket) = sockets().await;
    let responder = Responder {
        binding: binding(),
        device: "dev_computer".into(),
        sign: computer_sign,
    };
    let phones = Phones(vec![("dev_phone".into(), phone_key)]);
    let computer = async move { accept(computer_socket, &responder, &phones).await };
    let phone = connect(
        phone_socket,
        shared(),
        "dev_phone",
        &phone_sign,
        ("dev_computer", other_key),
    );
    let (_, phone) = tokio::join!(computer, phone);
    assert_eq!(phone.err(), Some(Failure::Auth));

    let (phone_sign, phone_key) = pair(1);
    let (computer_sign, computer_key) = pair(2);
    let (phone_socket, computer_socket) = sockets().await;
    let responder = Responder {
        binding: binding(),
        device: "dev_computer".into(),
        sign: computer_sign,
    };
    let phones = Phones(vec![("dev_phone".into(), phone_key)]);
    let mut other = binding();
    other.tenant_id = "another-org".into();
    let computer = async move { accept(computer_socket, &responder, &phones).await };
    let phone = connect(
        phone_socket,
        &other,
        "dev_phone",
        &phone_sign,
        ("dev_computer", computer_key),
    );
    let (computer, phone) = tokio::join!(computer, phone);
    assert!(
        computer.is_err() && phone.is_err(),
        "another organization's prologue fails"
    );
}

#[tokio::test(start_paused = true)]
async fn a_silent_peer_times_out_before_auth() {
    let (computer_sign, _) = pair(2);
    let (_phone_socket, computer_socket) = sockets().await;
    let responder = Responder {
        binding: binding(),
        device: "dev_computer".into(),
        sign: computer_sign,
    };
    let phones = Phones(vec![]);
    assert_eq!(
        accept(computer_socket, &responder, &phones).await.err(),
        Some(Failure::Timeout)
    );
}
