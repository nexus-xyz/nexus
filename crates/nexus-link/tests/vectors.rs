//! The cacophony test vector for Noise_NN_25519_ChaChaPoly_SHA256 (the copy in snow's `tests/vectors/cacophony.txt`):
//! fixed ephemerals, a prologue and payloads, both handshake messages, the handshake hash and four transport messages.

use nexus_link::noise::{Handshake, Role};

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
        .collect()
}

fn key(text: &str) -> [u8; 32] {
    hex(text).try_into().expect("32 bytes")
}

const PROLOGUE: &str = "4a6f686e2047616c74";
const INIT_EPHEMERAL: &str = "893e28b9dc6ca8d611ab664754b8ceb7bac5117349a4439a6b0569da977c464a";
const RESP_EPHEMERAL: &str = "bbdb4cdbd309f1a1f2e1456967fe288cadd6f712d65dc7b7793d5e63da6b375b";
const HANDSHAKE_HASH: &str = "9223fec1b892ec9d0dc2fb3bbeb261f170d1ea679f9c44ccf34aa131b4f5d97e";
const MESSAGES: [(&str, &str); 6] = [
    (
        "4c756477696720766f6e204d69736573",
        "ca35def5ae56cec33dc2036731ab14896bc4c75dbb07a61f879f8e3afa4c79444c756477696720766f6e204d69736573",
    ),
    (
        "4d757272617920526f746862617264",
        "95ebc60d2b1fa672c1f46a8aa265ef51bfe38e7ccb39ec5be34069f144808843a0ff96bdf86b579ef7dbf94e812a7470b903c20a85a87e3a1fe863264ae547",
    ),
    (
        "462e20412e20486179656b",
        "eb1a3e3d80c1792b1bb9cb0e1382f8d8322bfb1ca7c4c8517bb686",
    ),
    (
        "4361726c204d656e676572",
        "c781b198d2a974eb1da2c7d518c000cf6396de87ca540963c03713",
    ),
    (
        "4a65616e2d426170746973746520536179",
        "c77048eb6919fdfe8fe45842bfc5b8d1ff50d1e20c717453ccdfe6176d805b996d",
    ),
    (
        "457567656e2042f6686d20766f6e2042617765726b",
        "61834d7069dcfb7a1adf8d5ac910f83fa04c73a67789895c6f5f995c5db2ce88e49b124178",
    ),
];

#[test]
fn cacophony_noise_nn_25519_chachapoly_sha256() {
    let prologue = hex(PROLOGUE);
    let mut initiator = Handshake::with_fixed_ephemeral(Role::Initiator, &prologue, key(INIT_EPHEMERAL));
    let mut responder = Handshake::with_fixed_ephemeral(Role::Responder, &prologue, key(RESP_EPHEMERAL));

    let (payload, ciphertext) = MESSAGES[0];
    let one = initiator.write_message(&hex(payload)).expect("message 1");
    assert_eq!(one, hex(ciphertext));
    assert_eq!(responder.read_message(&one).expect("read 1"), hex(payload));

    let (payload, ciphertext) = MESSAGES[1];
    let two = responder.write_message(&hex(payload)).expect("message 2");
    assert_eq!(two, hex(ciphertext));
    assert_eq!(initiator.read_message(&two).expect("read 2"), hex(payload));

    assert_eq!(initiator.hash().to_vec(), hex(HANDSHAKE_HASH));
    assert_eq!(responder.hash().to_vec(), hex(HANDSHAKE_HASH));
    let mut initiator = initiator.split().expect("split");
    let mut responder = responder.split().expect("split");
    for (index, (payload, ciphertext)) in MESSAGES[2..].iter().enumerate() {
        let (sender, receiver) = if index % 2 == 0 {
            (&mut initiator, &mut responder)
        } else {
            (&mut responder, &mut initiator)
        };
        let sealed = sender.encrypt(&hex(payload)).expect("seal");
        assert_eq!(sealed, hex(ciphertext), "transport message {}", index + 2);
        assert_eq!(receiver.decrypt(&sealed).expect("open"), hex(payload));
    }
}
