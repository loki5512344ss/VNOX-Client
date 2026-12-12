//! URL parsing and the allow-list policy for update requests.

use std::time::Duration;

use crate::update::UpdateError;

/// Which URLs the updater may fetch.
#[derive(Clone, Debug)]
pub struct HttpPolicy {
    /// Lower case host names that may be contacted, including after a redirect.
    pub allowed_hosts: Vec<String>,
    /// When true only `https://` URLs are accepted. Only tests turn this off.
    pub require_https: bool,
    pub max_redirects: u8,
    /// Limit for connecting and for receiving the response headers.
    pub connect_timeout: Duration,
    /// Limit for reading each chunk of the body, so a stalled server cannot hang an update.
    pub read_timeout: Duration,
}

impl HttpPolicy {
    /// The production policy: HTTPS to the release hosts only.
    pub fn production() -> Self {
        Self {
            allowed_hosts: crate::update::RELEASE_HOSTS
                .iter()
                .map(|host| (*host).to_string())
                .collect(),
            require_https: true,
            max_redirects: 3,
            connect_timeout: Duration::from_secs(15),
            read_timeout: Duration::from_secs(30),
        }
    }
}

/// A parsed `http(s)` URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    pub https: bool,
    pub host: String,
    pub port: u16,
    /// Path and query, always starting with `/`.
    pub target: String,
}

impl Url {
    /// Parses and validates `text` against `policy`.
    pub fn parse(text: &str, policy: &HttpPolicy) -> Result<Url, UpdateError> {
        let reject = |why: &str| UpdateError::UrlRejected(format!("{why}: {text}"));
        if !text.is_ascii() || text.bytes().any(|b| b.is_ascii_control() || b == b' ') {
            return Err(reject("invalid characters"));
        }
        let (https, rest) = if let Some(rest) = text.strip_prefix("https://") {
            (true, rest)
        } else if let Some(rest) = text.strip_prefix("http://") {
            if policy.require_https {
                return Err(reject("plain HTTP is not allowed"));
            }
            (false, rest)
        } else {
            return Err(reject("unsupported scheme"));
        };
        let rest = rest.split('#').next().unwrap_or("");
        let (authority, target) = match rest.find(['/', '?']) {
            Some(index) => {
                let (authority, tail) = rest.split_at(index);
                let target = if tail.starts_with('/') {
                    tail.to_string()
                } else {
                    format!("/{tail}")
                };
                (authority, target)
            }
            None => (rest, "/".to_string()),
        };
        if authority.contains('@') || authority.is_empty() || authority.starts_with('[') {
            return Err(reject("invalid authority"));
        }
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) => (
                host,
                port.parse::<u16>().map_err(|_| reject("invalid port"))?,
            ),
            None => (authority, if https { 443 } else { 80 }),
        };
        let host = host.to_ascii_lowercase();
        if !policy.allowed_hosts.contains(&host) {
            return Err(reject("host is not allowed"));
        }
        Ok(Url {
            https,
            host,
            port,
            target,
        })
    }

    pub(super) fn origin(&self) -> String {
        let scheme = if self.https { "https" } else { "http" };
        format!("{scheme}://{}:{}", self.host, self.port)
    }
}
