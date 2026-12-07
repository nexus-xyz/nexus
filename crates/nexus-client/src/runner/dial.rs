//! One WebSocket to Gateway, as `nexus-host` dials its relay: TLS through ring and the system's roots, HTTP/1.1.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderName, HeaderValue};

/// A dial that has not answered in this long has failed.
const DIAL_TIMEOUT: Duration = Duration::from_secs(20);

pub trait Duplex: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Duplex for T {}

pub type Socket = WebSocketStream<Box<dyn Duplex>>;

/// Why a dial failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialError {
    /// The HTTP status when Gateway answered the upgrade with one.
    pub status: Option<u16>,
    pub message: String,
}

impl DialError {
    fn network(error: impl std::fmt::Display) -> DialError {
        DialError {
            status: None,
            message: error.to_string(),
        }
    }

    /// The token is wrong or revoked (401, 403), or the runner is too old (426): trying again will not help.
    pub fn is_final(&self) -> bool {
        matches!(self.status, Some(401 | 403 | 426))
    }
}

impl std::fmt::Display for DialError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.status {
            Some(status) => write!(f, "Gateway answered {status}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

/// `https://gw/` and `/v1/…` as `wss://gw/v1/…`. Plain `http` or `ws` is accepted for a loopback host only, so a
/// wrong address never sends a token in clear text.
pub fn ws_url(gateway: &str, path: &str) -> Result<String, String> {
    let base = gateway.trim().trim_end_matches('/');
    let (scheme, rest, plain) = if let Some(rest) = base.strip_prefix("https://") {
        ("wss://", rest, false)
    } else if let Some(rest) = base.strip_prefix("http://") {
        ("ws://", rest, true)
    } else if let Some(rest) = base.strip_prefix("wss://") {
        ("wss://", rest, false)
    } else if let Some(rest) = base.strip_prefix("ws://") {
        ("ws://", rest, true)
    } else {
        return Err(format!("{gateway:?} is not a Nexus address."));
    };
    if plain && !is_loopback(rest) {
        return Err(format!(
            "{gateway:?} is not a secure Nexus address (https is required)."
        ));
    }
    Ok(format!("{scheme}{rest}{path}"))
}

fn is_loopback(authority: &str) -> bool {
    let authority = authority.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return false;
    }
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => authority.rsplit_once(':').map_or(authority, |(host, _)| host),
    };
    host.eq_ignore_ascii_case("localhost") || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

fn tls() -> Result<Arc<rustls::ClientConfig>, String> {
    static CONFIG: OnceLock<Result<Arc<rustls::ClientConfig>, String>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            use rustls_platform_verifier::BuilderVerifierExt as _;
            let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
            let mut config = rustls::ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .map_err(|e| e.to_string())?
                .with_platform_verifier()
                .map_err(|e| e.to_string())?
                .with_no_client_auth();
            config.alpn_protocols = vec![b"http/1.1".to_vec()];
            Ok(Arc::new(config))
        })
        .clone()
}

/// What Gateway said with a refusal: its text, short and on one line.
fn refusal(status: u16, body: Option<&[u8]>) -> DialError {
    let text = body
        .and_then(|body| std::str::from_utf8(body).ok())
        .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|text| !text.is_empty())
        .map(|text| text.chars().take(300).collect::<String>())
        .unwrap_or_else(|| "no reason given".to_string());
    DialError {
        status: Some(status),
        message: text,
    }
}

/// One WebSocket to `url` with `headers`.
pub async fn dial(url: &str, headers: &[(String, String)]) -> Result<Socket, DialError> {
    let dialing = async {
        let mut request = url.into_client_request().map_err(DialError::network)?;
        for (name, value) in headers {
            let name = HeaderName::from_bytes(name.as_bytes()).map_err(DialError::network)?;
            let mut value = HeaderValue::from_str(value).map_err(DialError::network)?;
            if name == tungstenite::http::header::AUTHORIZATION {
                value.set_sensitive(true);
            }
            request.headers_mut().insert(name, value);
        }
        let uri = request.uri().clone();
        let secure = uri.scheme_str() == Some("wss");
        let host = uri
            .host()
            .map(|host| host.trim_start_matches('[').trim_end_matches(']').to_string())
            .ok_or_else(|| DialError::network("the address has no host"))?;
        let port = uri.port_u16().unwrap_or(if secure { 443 } else { 80 });
        let tcp = TcpStream::connect((host.as_str(), port))
            .await
            .map_err(DialError::network)?;
        let _ = tcp.set_nodelay(true);
        let stream: Box<dyn Duplex> = if secure {
            let connector = tokio_rustls::TlsConnector::from(tls().map_err(DialError::network)?);
            let name = rustls::pki_types::ServerName::try_from(host).map_err(DialError::network)?;
            Box::new(connector.connect(name, tcp).await.map_err(DialError::network)?)
        } else {
            Box::new(tcp)
        };
        match tokio_tungstenite::client_async(request, stream).await {
            Ok((socket, _)) => Ok(socket),
            Err(tungstenite::Error::Http(response)) => {
                Err(refusal(response.status().as_u16(), response.body().as_deref()))
            }
            Err(error) => Err(DialError::network(error)),
        }
    };
    tokio::time::timeout(DIAL_TIMEOUT, dialing)
        .await
        .unwrap_or_else(|_| Err(DialError::network("Gateway did not answer in time")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn https_becomes_wss_and_clear_text_is_for_loopback_only() {
        assert_eq!(
            ws_url("https://gw.example/", "/v1/x").expect("ok"),
            "wss://gw.example/v1/x"
        );
        assert_eq!(
            ws_url("http://127.0.0.1:8080", "/v1/x").expect("ok"),
            "ws://127.0.0.1:8080/v1/x"
        );
        assert!(ws_url("http://gw.example", "/v1/x").is_err());
        assert!(ws_url("http://localhost@evil.example", "/v1/x").is_err());
        assert!(ws_url("gw.example", "/v1/x").is_err());
    }

    #[test]
    fn a_wrong_token_or_an_old_runner_is_final() {
        assert!(refusal(401, None).is_final() && refusal(426, None).is_final());
        assert!(!refusal(502, None).is_final() && !DialError::network("x").is_final());
    }
}
