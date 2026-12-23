//! Choose a Board only for the signed-in organization. The server enforces membership on every request.
use nexus_client::{base::sha256_hex, config::GATEWAY_URL};
use nexus_desktop_updates::Channel;

pub(super) enum BoardTarget {
    Off,
    Development(String),
    Beta { origin: String, org_sha256: String },
}

impl BoardTarget {
    pub(super) fn for_build(
        release: Option<&str>,
        local: Option<&str>,
        origin: Option<&str>,
        org_sha256: Option<&str>,
    ) -> Self {
        let Some(version) = release else {
            return match local {
                Some(url) if !url.trim().is_empty() => Self::Development(url.to_owned()),
                _ => Self::Off,
            };
        };
        let (Some(Channel::Beta), Some(origin), Some(org_sha256)) = (Channel::of(version), origin, org_sha256) else {
            return Self::Off;
        };
        // A release setting must never redirect the signed-in person's token to another origin or path.
        let Ok(url) = url::Url::parse(origin) else {
            return Self::Off;
        };
        if url.scheme() != "https"
            || url.port().is_some()
            || !url
                .domain()
                .is_some_and(|name| name.ends_with(".prod.factory.nexus.xyz"))
            || url.origin().ascii_serialization() != origin
            || org_sha256.len() != 64
            || !org_sha256.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Self::Off;
        }
        Self::Beta {
            origin: origin.to_owned(),
            org_sha256: org_sha256.to_ascii_lowercase(),
        }
    }

    pub(super) fn workspace(&self, gateway: &str, org: &str) -> Option<String> {
        match self {
            Self::Development(url) => Some(url.clone()),
            Self::Beta { origin, org_sha256 }
                if gateway.trim_end_matches('/') == GATEWAY_URL
                    && !org.is_empty()
                    && sha256_hex(&[org.as_bytes()]) == *org_sha256 =>
            {
                Some(format!("{origin}/w/{org}"))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "board_tests.rs"]
mod tests;
