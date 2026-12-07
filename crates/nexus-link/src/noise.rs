//! Noise_NN_25519_ChaChaPoly_SHA256, as the Noise Protocol Framework (revision 34) specifies it: two messages, `-> e`
//! and `<- e, ee`, then a split into one cipher per direction. Only this pattern is built. X25519 is curve25519-dalek's,
//! ChaCha20-Poly1305, HMAC-SHA256 and SHA-256 are ring's. The cacophony test vectors check it (`tests/vectors.rs`).

use curve25519_dalek::montgomery::MontgomeryPoint;
use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, Nonce, UnboundKey};
use ring::{digest, hmac};
use zeroize::Zeroizing;

/// The protocol name. It is exactly 32 bytes, so it is the first handshake hash as it is.
pub const PROTOCOL: &str = "Noise_NN_25519_ChaChaPoly_SHA256";
/// The largest Noise message: one WebSocket binary frame.
pub const MAX_MESSAGE: usize = 65_535;
/// The AEAD tag on every encrypted payload.
pub const TAG: usize = 16;

const KEY: usize = 32;

/// Why a Noise step failed. The words name no key and no content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// A message is malformed, too long, or out of turn.
    Malformed,
    /// A ciphertext did not open: a wrong key, a changed byte or a replay.
    Decrypt,
    /// The other side's ephemeral key gave an all-zero shared secret.
    WeakKey,
    /// A cipher reached its message limit.
    Exhausted,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Error::Malformed => "link: a Noise message is malformed",
            Error::Decrypt => "link: a Noise message did not open",
            Error::WeakKey => "link: the peer's ephemeral key is weak",
            Error::Exhausted => "link: the link sent its last message under these keys",
        })
    }
}

impl std::error::Error for Error {}

/// Which side of the handshake: the phone dials and writes first, the computer answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Initiator,
    Responder,
}

/// One X25519 ephemeral key pair. The secret is wiped on drop.
struct Ephemeral {
    secret: Zeroizing<[u8; KEY]>,
    public: [u8; KEY],
}

impl Ephemeral {
    fn from_secret(secret: [u8; KEY]) -> Ephemeral {
        let public = MontgomeryPoint::mul_base_clamped(secret).to_bytes();
        Ephemeral {
            secret: Zeroizing::new(secret),
            public,
        }
    }

    fn generate() -> Ephemeral {
        let mut secret = [0u8; KEY];
        // The operating system's randomness; without it no link can be made safely.
        #[allow(clippy::expect_used)]
        getrandom::fill(&mut secret).expect("the operating system gives randomness");
        Ephemeral::from_secret(secret)
    }

    fn dh(&self, public: &[u8; KEY]) -> Result<Zeroizing<[u8; KEY]>, Error> {
        let shared = Zeroizing::new(MontgomeryPoint(*public).mul_clamped(*self.secret).to_bytes());
        if shared.iter().all(|byte| *byte == 0) {
            return Err(Error::WeakKey);
        }
        Ok(shared)
    }
}

fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; KEY] {
    let key = hmac::Key::new(hmac::HMAC_SHA256, key);
    let mut context = hmac::Context::with_key(&key);
    for part in parts {
        context.update(part);
    }
    let mut out = [0u8; KEY];
    out.copy_from_slice(context.sign().as_ref());
    out
}

/// Noise's HKDF with two outputs.
fn hkdf(chaining: &[u8; KEY], input: &[u8]) -> (Zeroizing<[u8; KEY]>, Zeroizing<[u8; KEY]>) {
    let temp = Zeroizing::new(hmac(chaining, &[input]));
    let first = Zeroizing::new(hmac(&temp[..], &[&[1]]));
    let second = Zeroizing::new(hmac(&temp[..], &[&first[..], &[2]]));
    (first, second)
}

fn sha256(parts: &[&[u8]]) -> [u8; KEY] {
    let mut context = digest::Context::new(&digest::SHA256);
    for part in parts {
        context.update(part);
    }
    let mut out = [0u8; KEY];
    out.copy_from_slice(context.finish().as_ref());
    out
}

/// One direction's ChaCha20-Poly1305 key and its implicit nonce counter.
pub struct Cipher {
    key: LessSafeKey,
    nonce: u64,
    /// The counter this cipher refuses to reach.
    limit: u64,
}

impl Cipher {
    fn new(key: &[u8; KEY], limit: u64) -> Cipher {
        // Any 32 bytes are a ChaCha20-Poly1305 key.
        #[allow(clippy::expect_used)]
        let key = LessSafeKey::new(UnboundKey::new(&CHACHA20_POLY1305, key).expect("a 32-byte key"));
        Cipher { key, nonce: 0, limit }
    }

    fn next_nonce(&mut self) -> Result<Nonce, Error> {
        if self.nonce >= self.limit {
            return Err(Error::Exhausted);
        }
        let mut bytes = [0u8; 12];
        bytes[4..].copy_from_slice(&self.nonce.to_le_bytes());
        self.nonce += 1;
        Ok(Nonce::assume_unique_for_key(bytes))
    }

    /// Encrypts `plaintext` with `ad`, and moves the nonce on.
    pub fn encrypt(&mut self, ad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, Error> {
        let nonce = self.next_nonce()?;
        let mut out = plaintext.to_vec();
        self.key
            .seal_in_place_append_tag(nonce, Aad::from(ad), &mut out)
            .map_err(|_| Error::Malformed)?;
        Ok(out)
    }

    /// Opens `ciphertext` with `ad`. The nonce moves on only when it opens.
    pub fn decrypt(&mut self, ad: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>, Error> {
        if ciphertext.len() < TAG {
            return Err(Error::Malformed);
        }
        if self.nonce >= self.limit {
            return Err(Error::Exhausted);
        }
        let mut bytes = [0u8; 12];
        bytes[4..].copy_from_slice(&self.nonce.to_le_bytes());
        let mut buffer = ciphertext.to_vec();
        let plain = self
            .key
            .open_in_place(Nonce::assume_unique_for_key(bytes), Aad::from(ad), &mut buffer)
            .map_err(|_| Error::Decrypt)?
            .len();
        self.nonce += 1;
        buffer.truncate(plain);
        Ok(buffer)
    }

    /// How many messages this cipher has handled.
    pub fn count(&self) -> u64 {
        self.nonce
    }
}

/// The two messages of the NN handshake, from either side.
pub struct Handshake {
    role: Role,
    chaining: Zeroizing<[u8; KEY]>,
    hash: [u8; KEY],
    key: Option<Zeroizing<[u8; KEY]>>,
    nonce: u64,
    ephemeral: Ephemeral,
    remote: Option<[u8; KEY]>,
    /// The next message's index: 0, 1, then 2 when it is done.
    step: u8,
    /// Each transport cipher's message limit.
    limit: u64,
}

impl Handshake {
    /// A new handshake with a fresh ephemeral key.
    pub fn new(role: Role, prologue: &[u8]) -> Handshake {
        Handshake::with_ephemeral(role, prologue, Ephemeral::generate())
    }

    /// A handshake with a fixed ephemeral secret, for test vectors and the shared fixture only.
    pub fn with_fixed_ephemeral(role: Role, prologue: &[u8], secret: [u8; KEY]) -> Handshake {
        Handshake::with_ephemeral(role, prologue, Ephemeral::from_secret(secret))
    }

    fn with_ephemeral(role: Role, prologue: &[u8], ephemeral: Ephemeral) -> Handshake {
        let mut hash = [0u8; KEY];
        hash.copy_from_slice(PROTOCOL.as_bytes());
        let chaining = Zeroizing::new(hash);
        let mut handshake = Handshake {
            role,
            chaining,
            hash,
            key: None,
            nonce: 0,
            ephemeral,
            remote: None,
            step: 0,
            limit: u64::MAX,
        };
        handshake.mix_hash(prologue);
        handshake
    }

    /// The transport ciphers refuse to reach `limit` messages each way (Device link v1 closes the link at 2^32).
    pub fn limit(mut self, limit: u64) -> Handshake {
        self.limit = limit;
        self
    }

    fn mix_hash(&mut self, data: &[u8]) {
        self.hash = sha256(&[&self.hash, data]);
    }

    fn mix_key(&mut self, input: &[u8]) {
        let (chaining, key) = hkdf(&self.chaining, input);
        self.chaining = chaining;
        self.key = Some(key);
        self.nonce = 0;
    }

    fn encrypt_and_hash(&mut self, plaintext: &[u8]) -> Result<Vec<u8>, Error> {
        let ciphertext = match &self.key {
            Some(key) => {
                let mut cipher = Cipher::new(key, u64::MAX);
                cipher.nonce = self.nonce;
                let out = cipher.encrypt(&self.hash, plaintext)?;
                self.nonce = cipher.nonce;
                out
            }
            None => plaintext.to_vec(),
        };
        self.mix_hash(&ciphertext);
        Ok(ciphertext)
    }

    fn decrypt_and_hash(&mut self, ciphertext: &[u8]) -> Result<Vec<u8>, Error> {
        let plaintext = match &self.key {
            Some(key) => {
                let mut cipher = Cipher::new(key, u64::MAX);
                cipher.nonce = self.nonce;
                let out = cipher.decrypt(&self.hash, ciphertext)?;
                self.nonce = cipher.nonce;
                out
            }
            None => ciphertext.to_vec(),
        };
        self.mix_hash(ciphertext);
        Ok(plaintext)
    }

    fn writes(&self) -> bool {
        matches!((self.role, self.step), (Role::Initiator, 0) | (Role::Responder, 1))
    }

    /// Writes the next handshake message with `payload`.
    pub fn write_message(&mut self, payload: &[u8]) -> Result<Vec<u8>, Error> {
        if self.step > 1 || !self.writes() {
            return Err(Error::Malformed);
        }
        let mut out = self.ephemeral.public.to_vec();
        let public = self.ephemeral.public;
        self.mix_hash(&public);
        if self.step == 1 {
            let remote = self.remote.ok_or(Error::Malformed)?;
            let shared = self.ephemeral.dh(&remote)?;
            self.mix_key(&shared[..]);
        }
        out.extend(self.encrypt_and_hash(payload)?);
        if out.len() > MAX_MESSAGE {
            return Err(Error::Malformed);
        }
        self.step += 1;
        Ok(out)
    }

    /// Reads the next handshake message and returns its payload.
    pub fn read_message(&mut self, message: &[u8]) -> Result<Vec<u8>, Error> {
        if self.step > 1 || self.writes() || message.len() < KEY || message.len() > MAX_MESSAGE {
            return Err(Error::Malformed);
        }
        let mut remote = [0u8; KEY];
        remote.copy_from_slice(&message[..KEY]);
        self.mix_hash(&remote);
        self.remote = Some(remote);
        if self.step == 1 {
            let shared = self.ephemeral.dh(&remote)?;
            self.mix_key(&shared[..]);
        }
        let payload = self.decrypt_and_hash(&message[KEY..])?;
        self.step += 1;
        Ok(payload)
    }

    /// Whether both messages went.
    pub fn finished(&self) -> bool {
        self.step == 2
    }

    /// The handshake hash `h`.
    pub fn hash(&self) -> [u8; KEY] {
        self.hash
    }

    /// Splits into the two transport ciphers. Fails before both messages went.
    pub fn split(self) -> Result<Transport, Error> {
        if !self.finished() {
            return Err(Error::Malformed);
        }
        let (first, second) = hkdf(&self.chaining, &[]);
        let (send, receive) = match self.role {
            Role::Initiator => (first, second),
            Role::Responder => (second, first),
        };
        Ok(Transport {
            send: Cipher::new(&send, self.limit),
            receive: Cipher::new(&receive, self.limit),
            hash: self.hash,
        })
    }
}

/// The link's two ciphers after the handshake, and its hash.
pub struct Transport {
    send: Cipher,
    receive: Cipher,
    hash: [u8; KEY],
}

impl Transport {
    /// The final handshake hash, which both identities sign.
    pub fn hash(&self) -> [u8; KEY] {
        self.hash
    }

    /// One transport message.
    pub fn encrypt(&mut self, plaintext: &[u8]) -> Result<Vec<u8>, Error> {
        if plaintext.len() + TAG > MAX_MESSAGE {
            return Err(Error::Malformed);
        }
        self.send.encrypt(&[], plaintext)
    }

    /// Opens one transport message.
    pub fn decrypt(&mut self, ciphertext: &[u8]) -> Result<Vec<u8>, Error> {
        if ciphertext.len() > MAX_MESSAGE {
            return Err(Error::Malformed);
        }
        self.receive.decrypt(&[], ciphertext)
    }

    /// Messages sent and received so far.
    pub fn counts(&self) -> (u64, u64) {
        (self.send.count(), self.receive.count())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_protocol_name_is_the_first_hash() {
        assert_eq!(PROTOCOL.len(), 32);
    }

    #[test]
    fn both_sides_agree_and_messages_go_both_ways() {
        let mut phone = Handshake::new(Role::Initiator, b"prologue");
        let mut computer = Handshake::new(Role::Responder, b"prologue");
        let one = phone.write_message(&[]).expect("message 1");
        assert_eq!(one.len(), 32);
        computer.read_message(&one).expect("read 1");
        let two = computer.write_message(&[]).expect("message 2");
        assert_eq!(two.len(), 48);
        phone.read_message(&two).expect("read 2");
        assert_eq!(phone.hash(), computer.hash());
        let (mut phone, mut computer) = (phone.split().expect("split"), computer.split().expect("split"));
        let sealed = phone.encrypt(b"hello").expect("seal");
        assert_eq!(computer.decrypt(&sealed).expect("open"), b"hello");
        assert_eq!(computer.decrypt(&sealed), Err(Error::Decrypt), "a replay does not open");
        let back = computer.encrypt(b"back").expect("seal");
        assert_eq!(phone.decrypt(&back).expect("open"), b"back");
    }

    #[test]
    fn another_prologue_fails_the_second_message() {
        let mut phone = Handshake::new(Role::Initiator, b"one");
        let mut computer = Handshake::new(Role::Responder, b"two");
        computer
            .read_message(&phone.write_message(&[]).expect("1"))
            .expect("read 1");
        let two = computer.write_message(&[]).expect("2");
        assert_eq!(phone.read_message(&two), Err(Error::Decrypt));
    }

    #[test]
    fn out_of_turn_and_short_messages_are_refused() {
        let mut computer = Handshake::new(Role::Responder, b"");
        assert_eq!(computer.write_message(&[]), Err(Error::Malformed));
        assert_eq!(computer.read_message(&[0; 31]), Err(Error::Malformed));
        assert!(Handshake::new(Role::Initiator, b"").split().is_err());
    }

    #[test]
    fn an_all_zero_ephemeral_is_refused() {
        let mut phone = Handshake::new(Role::Initiator, b"");
        let mut computer = Handshake::new(Role::Responder, b"");
        phone.write_message(&[]).expect("1");
        computer.read_message(&[0; 32]).expect("the first read has no DH yet");
        assert_eq!(computer.write_message(&[]), Err(Error::WeakKey));
    }

    #[test]
    fn a_cipher_stops_at_its_limit() {
        let mut phone = Handshake::new(Role::Initiator, b"").limit(2);
        let mut computer = Handshake::new(Role::Responder, b"").limit(2);
        computer
            .read_message(&phone.write_message(&[]).expect("1"))
            .expect("read 1");
        phone
            .read_message(&computer.write_message(&[]).expect("2"))
            .expect("read 2");
        let mut phone = phone.split().expect("split");
        phone.encrypt(b"a").expect("1");
        phone.encrypt(b"b").expect("2");
        assert_eq!(phone.encrypt(b"c"), Err(Error::Exhausted));
    }
}
