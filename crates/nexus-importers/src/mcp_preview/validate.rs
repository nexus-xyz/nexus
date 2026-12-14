use super::Error;
use crate::mcp;

pub(super) fn variable(name: &str) -> bool {
    !name.is_empty()
        && !name.as_bytes()[0].is_ascii_digit()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn credential_header(word: &str) -> bool {
    let Some((field, _)) = word.split_once(':') else {
        return false;
    };
    let name = field.rsplit('=').next().unwrap_or(field);
    let name = name.strip_prefix("-H").unwrap_or(name);
    name.eq_ignore_ascii_case("cookie") || mcp::looks_secret(&format!("{name}=x"))
}

pub(super) fn validate_command(command: &str, args: &[String]) -> Result<(), Error> {
    if command.trim().is_empty() {
        return Err(Error::InvalidCommand);
    }
    for part in std::iter::once(command).chain(args.iter().map(String::as_str)) {
        if part.chars().any(char::is_control) {
            return Err(Error::InvalidCommand);
        }
        for word in part.split_whitespace() {
            if mcp::looks_secret(word)
                || mcp::secret_flag(word)
                || word.eq_ignore_ascii_case("bearer")
                || word.split_once('=').is_some_and(|(_, value)| mcp::looks_secret(value))
                || credential_header(word)
            {
                return Err(Error::PossibleSecret);
            }
            if word.contains("://") {
                let address = word
                    .split_once('=')
                    .filter(|(key, _)| key.starts_with('-'))
                    .map_or(word, |(_, url)| url);
                validate_url(address)?;
            }
        }
    }
    Ok(())
}

pub(super) fn validate_url(raw: &str) -> Result<(), Error> {
    let Some((scheme, rest)) = raw.split_once("://") else {
        return Err(Error::InvalidUrl);
    };
    if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https")
        || rest.starts_with('/')
        || raw.chars().any(|c| c.is_whitespace() || c.is_control())
        || raw.contains('\\')
    {
        return Err(Error::InvalidUrl);
    }
    // The preview retains the original address. URL parsing removes dot segments.
    let location = rest.split(['?', '#']).next().unwrap_or_default();
    for segment in location.split('/').skip(1) {
        let decoded = percent_encoding::percent_decode_str(segment)
            .decode_utf8()
            .map_err(|_| Error::InvalidUrl)?;
        if mcp::looks_secret(segment) || decoded.split('/').any(mcp::looks_secret) {
            return Err(Error::PossibleSecret);
        }
    }
    let url = url::Url::parse(raw).map_err(|_| Error::InvalidUrl)?;
    if !matches!(url.scheme(), "http" | "https") || !url.has_host() {
        return Err(Error::InvalidUrl);
    }
    if rest
        .split(['/', '?', '#'])
        .next()
        .is_some_and(|authority| authority.contains('@'))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.query_pairs().any(|(key, value)| {
            mcp::looks_secret(&format!("{key}=x"))
                || mcp::looks_secret(&value)
                || matches!(
                    key.to_ascii_lowercase().as_str(),
                    "sig" | "signature" | "access_token" | "code" | "credential" | "x-amz-signature"
                )
        })
    {
        return Err(Error::PossibleSecret);
    }
    Ok(())
}
