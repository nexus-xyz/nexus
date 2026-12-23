//! How a call fails ([`nexus_client_core::error`], at its old path), and reqwest's failures read as such.

pub use nexus_client_core::error::*;

/// A transport failure as the TypeScript client words it. `Unreachable` keeps the whole cause chain, so the caller can
/// tell a TLS failure ("invalid peer certificate: UnknownIssuer") from a refused connection.
pub(crate) fn transport(error: &reqwest::Error) -> Error {
    if error.is_timeout() {
        Error::Transport(Transport::Timeout)
    } else if error.is_connect() || error.is_request() || error.is_body() || error.is_decode() {
        let mut text = error.to_string();
        let mut source = std::error::Error::source(error);
        while let Some(cause) = source {
            text.push_str(&format!(": {cause}"));
            source = cause.source();
        }
        Error::Transport(Transport::Unreachable(text))
    } else {
        Error::Transport(Transport::Other(error.to_string()))
    }
}
