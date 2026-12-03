//! In-memory handshakes between the client side Nexus builds and servers with and without post-quantum support.
//! The certificate is not checked: these tests are about the key exchange only.

use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, aws_lc_rs};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, HandshakeKind, NamedGroup, ServerConfig, ServerConnection,
    SignatureScheme,
};

#[derive(Debug)]
struct AnyServer;

impl ServerCertVerifier for AnyServer {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }
    fn verify_tls13_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }
}

#[derive(Debug)]
struct OneKey(Arc<CertifiedKey>);

impl ResolvesServerCert for OneKey {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }
}

/// The client half as [`crate::install_tls`] sets it up for every outbound call.
fn client() -> ClientConnection {
    let config = ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .expect("client config")
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(AnyServer))
        .with_no_client_auth();
    ClientConnection::new(
        Arc::new(config),
        ServerName::try_from("example.test").expect("server name"),
    )
    .expect("client connection")
}

/// A server that offers only `groups`, on `versions`.
fn server(groups: &[NamedGroup], versions: &[&'static rustls::SupportedProtocolVersion]) -> ServerConnection {
    let base = aws_lc_rs::default_provider();
    let kx_groups = aws_lc_rs::ALL_KX_GROUPS
        .iter()
        .copied()
        .filter(|g| groups.contains(&g.name()))
        .collect();
    let provider = Arc::new(CryptoProvider { kx_groups, ..base });
    let pkcs8 = ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).expect("test key");
    let der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(pkcs8.as_ref().to_vec()));
    let key = provider.key_provider.load_private_key(der).expect("load test key");
    let certified = CertifiedKey::new(vec![CertificateDer::from(vec![0u8; 8])], key);
    let config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(versions)
        .expect("server config")
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(OneKey(Arc::new(certified))));
    ServerConnection::new(Arc::new(config)).expect("server connection")
}

/// Runs the handshake in memory and returns the group the client ended on and how many round trips it took.
fn handshake(mut server: ServerConnection) -> (NamedGroup, HandshakeKind) {
    let mut client = client();
    while client.is_handshaking() || server.is_handshaking() {
        let mut wire = Vec::new();
        while client.wants_write() {
            client.write_tls(&mut wire).expect("client writes");
        }
        server.read_tls(&mut wire.as_slice()).expect("server reads");
        server.process_new_packets().expect("server processes");
        let mut wire = Vec::new();
        while server.wants_write() {
            server.write_tls(&mut wire).expect("server writes");
        }
        client.read_tls(&mut wire.as_slice()).expect("client reads");
        client.process_new_packets().expect("client processes");
    }
    (
        client
            .negotiated_key_exchange_group()
            .expect("a negotiated group")
            .name(),
        client.handshake_kind().expect("a finished handshake"),
    )
}

#[test]
fn the_client_offers_the_hybrid_post_quantum_group_first() {
    let first = aws_lc_rs::default_provider().kx_groups[0].name();
    assert_eq!(first, NamedGroup::X25519MLKEM768);
}

#[test]
fn a_post_quantum_server_gets_the_hybrid_group_in_one_round_trip() {
    let groups = [NamedGroup::X25519MLKEM768, NamedGroup::X25519];
    let got = handshake(server(&groups, rustls::DEFAULT_VERSIONS));
    assert_eq!(got, (NamedGroup::X25519MLKEM768, HandshakeKind::Full));
}

#[test]
fn a_classical_server_still_gets_x25519_in_one_round_trip() {
    let got = handshake(server(&[NamedGroup::X25519], rustls::DEFAULT_VERSIONS));
    assert_eq!(got, (NamedGroup::X25519, HandshakeKind::Full));
}

#[test]
fn a_p256_only_server_still_connects() {
    let (group, _) = handshake(server(&[NamedGroup::secp256r1], rustls::DEFAULT_VERSIONS));
    assert_eq!(group, NamedGroup::secp256r1);
}

#[test]
fn a_tls12_only_server_still_connects() {
    let (group, kind) = handshake(server(&[NamedGroup::X25519], &[&rustls::version::TLS12]));
    assert_eq!((group, kind), (NamedGroup::X25519, HandshakeKind::Full));
}
