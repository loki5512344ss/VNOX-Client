//! A small, strict HTTP/1.1 GET client for the updater.
//!
//! It only talks to allow-listed hosts, over HTTPS unless a test policy says otherwise, follows a
//! bounded number of redirects (each one re-checked against the same policy) and never keeps more
//! than a caller-given number of body bytes.

use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

use super::UpdateError;

const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_HEADER_LINES: usize = 100;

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
    /// The production policy: HTTPS to the release host only.
    pub fn production() -> Self {
        Self {
            allowed_hosts: vec![super::RELEASE_HOST.to_string()],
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

    fn origin(&self) -> String {
        let scheme = if self.https { "https" } else { "http" };
        format!("{scheme}://{}:{}", self.host, self.port)
    }
}

fn tls_config() -> Result<Arc<rustls::ClientConfig>, UpdateError> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| UpdateError::Network(error.to_string()))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

async fn within<T>(
    limit: Duration,
    what: &str,
    future: impl std::future::Future<Output = std::io::Result<T>>,
) -> Result<T, UpdateError> {
    match tokio::time::timeout(limit, future).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(UpdateError::Network(format!("{what}: {error}"))),
        Err(_) => Err(UpdateError::Network(format!("{what}: timed out"))),
    }
}

/// Fetches `url` and feeds the body to `sink` in pieces. The body must not exceed `max_bytes`;
/// a larger announced or actual body aborts the transfer with [`UpdateError::TooLarge`].
pub async fn fetch(
    policy: &HttpPolicy,
    url: &str,
    max_bytes: u64,
    sink: &mut (dyn FnMut(&[u8]) -> Result<(), UpdateError> + Send),
) -> Result<(), UpdateError> {
    let mut current = Url::parse(url, policy)?;
    for _ in 0..=policy.max_redirects {
        match fetch_once(policy, &current, max_bytes, sink).await? {
            Outcome::Done => return Ok(()),
            Outcome::Redirect(location) => {
                let next = if location.starts_with('/') {
                    format!("{}{}", current.origin(), location)
                } else {
                    location
                };
                current = Url::parse(&next, policy)?;
            }
        }
    }
    Err(UpdateError::Network("too many redirects".into()))
}

/// Convenience wrapper that collects the body in memory.
pub async fn fetch_bytes(
    policy: &HttpPolicy,
    url: &str,
    max_bytes: u64,
) -> Result<Vec<u8>, UpdateError> {
    let mut body = Vec::new();
    fetch(policy, url, max_bytes, &mut |chunk| {
        body.extend_from_slice(chunk);
        Ok(())
    })
    .await?;
    Ok(body)
}

enum Outcome {
    Done,
    Redirect(String),
}

async fn fetch_once(
    policy: &HttpPolicy,
    url: &Url,
    max_bytes: u64,
    sink: &mut (dyn FnMut(&[u8]) -> Result<(), UpdateError> + Send),
) -> Result<Outcome, UpdateError> {
    let tcp = within(
        policy.connect_timeout,
        "connect",
        TcpStream::connect((url.host.as_str(), url.port)),
    )
    .await?;
    if url.https {
        let name = rustls::pki_types::ServerName::try_from(url.host.clone())
            .map_err(|_| UpdateError::UrlRejected(url.host.clone()))?;
        let connector = tokio_rustls::TlsConnector::from(tls_config()?);
        let tls = within(
            policy.connect_timeout,
            "tls handshake",
            connector.connect(name, tcp),
        )
        .await?;
        exchange(policy, url, tls, max_bytes, sink).await
    } else {
        exchange(policy, url, tcp, max_bytes, sink).await
    }
}

async fn read_line<R: AsyncRead + Unpin>(
    reader: &mut BufReader<R>,
    timeout: Duration,
    budget: &mut usize,
) -> Result<String, UpdateError> {
    let mut line = Vec::new();
    let read = within(timeout, "read", async {
        reader
            .take(*budget as u64 + 1)
            .read_until(b'\n', &mut line)
            .await
    })
    .await?;
    if read == 0 || read > *budget || !line.ends_with(b"\n") {
        return Err(UpdateError::Network(
            "malformed or oversized response".into(),
        ));
    }
    *budget -= read;
    let text = String::from_utf8_lossy(&line);
    Ok(text.trim_end_matches(['\r', '\n']).to_string())
}

async fn exchange<S>(
    policy: &HttpPolicy,
    url: &Url,
    stream: S,
    max_bytes: u64,
    sink: &mut (dyn FnMut(&[u8]) -> Result<(), UpdateError> + Send),
) -> Result<Outcome, UpdateError>
where
    S: AsyncRead + AsyncWriteExt + Unpin,
{
    let mut stream = stream;
    let request = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: vnox-client-updater/{}\r\nAccept: */*\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n",
        url.target,
        url.host,
        super::CLIENT_VERSION
    );
    within(policy.connect_timeout, "send request", async {
        stream.write_all(request.as_bytes()).await?;
        stream.flush().await
    })
    .await?;

    let mut reader = BufReader::new(stream);
    let mut budget = MAX_HEADER_BYTES;
    let status_line = read_line(&mut reader, policy.connect_timeout, &mut budget).await?;
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .filter(|_| status_line.starts_with("HTTP/1."))
        .ok_or_else(|| UpdateError::Network("malformed status line".into()))?;

    let mut content_length: Option<u64> = None;
    let mut chunked = false;
    let mut location = None;
    for _ in 0..MAX_HEADER_LINES {
        let line = read_line(&mut reader, policy.connect_timeout, &mut budget).await?;
        if line.is_empty() {
            return finish(
                policy,
                &mut reader,
                status,
                content_length,
                chunked,
                location,
                max_bytes,
                sink,
            )
            .await;
        }
        if let Some((name, value)) = line.split_once(':') {
            let value = value.trim();
            match name.trim().to_ascii_lowercase().as_str() {
                "content-length" => {
                    content_length = Some(
                        value
                            .parse()
                            .map_err(|_| UpdateError::Network("bad content-length".into()))?,
                    );
                }
                "transfer-encoding" => chunked = value.eq_ignore_ascii_case("chunked"),
                "location" => location = Some(value.to_string()),
                _ => {}
            }
        }
    }
    Err(UpdateError::Network("too many response headers".into()))
}

#[allow(clippy::too_many_arguments)]
async fn finish<R: AsyncRead + Unpin>(
    policy: &HttpPolicy,
    reader: &mut BufReader<R>,
    status: u16,
    content_length: Option<u64>,
    chunked: bool,
    location: Option<String>,
    max_bytes: u64,
    sink: &mut (dyn FnMut(&[u8]) -> Result<(), UpdateError> + Send),
) -> Result<Outcome, UpdateError> {
    if matches!(status, 301 | 302 | 303 | 307 | 308) {
        return location
            .map(Outcome::Redirect)
            .ok_or_else(|| UpdateError::Network("redirect without location".into()));
    }
    if status != 200 {
        return Err(UpdateError::Http(status));
    }
    if content_length.is_some_and(|length| length > max_bytes) {
        return Err(UpdateError::TooLarge);
    }
    let mut total: u64 = 0;
    let mut emit = |data: &[u8]| -> Result<(), UpdateError> {
        total += data.len() as u64;
        if total > max_bytes {
            return Err(UpdateError::TooLarge);
        }
        sink(data)
    };
    if chunked {
        loop {
            let mut budget = 1024;
            let size_line = read_line(reader, policy.read_timeout, &mut budget).await?;
            let size_text = size_line.split(';').next().unwrap_or("").trim();
            let mut size = u64::from_str_radix(size_text, 16)
                .map_err(|_| UpdateError::Network("bad chunk size".into()))?;
            if size == 0 {
                return Ok(Outcome::Done);
            }
            if size > max_bytes {
                return Err(UpdateError::TooLarge);
            }
            let mut buffer = [0u8; 16 * 1024];
            while size > 0 {
                let want = size.min(buffer.len() as u64) as usize;
                let read = within(
                    policy.read_timeout,
                    "read body",
                    reader.read(&mut buffer[..want]),
                )
                .await?;
                if read == 0 {
                    return Err(UpdateError::Network("truncated body".into()));
                }
                emit(&buffer[..read])?;
                size -= read as u64;
            }
            let mut budget = 16;
            read_line(reader, policy.read_timeout, &mut budget).await?;
        }
    }
    let mut buffer = [0u8; 16 * 1024];
    loop {
        let read = within(policy.read_timeout, "read body", reader.read(&mut buffer)).await?;
        if read == 0 {
            break;
        }
        emit(&buffer[..read])?;
    }
    match content_length {
        Some(length) if length != total => Err(UpdateError::Network("truncated body".into())),
        _ => Ok(Outcome::Done),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_policy() -> HttpPolicy {
        HttpPolicy {
            allowed_hosts: vec!["127.0.0.1".into(), "git.wihuk.pro".into()],
            require_https: false,
            max_redirects: 3,
            connect_timeout: Duration::from_secs(2),
            read_timeout: Duration::from_secs(2),
        }
    }

    #[test]
    fn production_policy_rejects_http_and_foreign_hosts() {
        let policy = HttpPolicy::production();
        assert!(Url::parse("https://git.wihuk.pro/a/b", &policy).is_ok());
        assert!(Url::parse("http://git.wihuk.pro/a", &policy).is_err());
        assert!(Url::parse("https://evil.example/a", &policy).is_err());
        assert!(Url::parse("https://git.wihuk.pro.evil.example/a", &policy).is_err());
        assert!(Url::parse("https://git.wihuk.pro@evil.example/a", &policy).is_err());
        assert!(Url::parse("ftp://git.wihuk.pro/a", &policy).is_err());
        assert!(Url::parse("https://GIT.wihuk.pro/a", &policy).is_ok());
    }

    #[tokio::test]
    async fn fetches_plain_body_and_chunked_body() {
        let server = crate::update::test_support::FakeServer::start().await;
        server.route("/plain", 200, b"hello".to_vec());
        server.route_chunked("/chunked", b"hello world".to_vec());
        let policy = test_policy();
        let got = fetch_bytes(&policy, &server.url("/plain"), 100)
            .await
            .unwrap();
        assert_eq!(got, b"hello");
        let got = fetch_bytes(&policy, &server.url("/chunked"), 100)
            .await
            .unwrap();
        assert_eq!(got, b"hello world");
    }

    #[tokio::test]
    async fn body_over_limit_is_rejected() {
        let server = crate::update::test_support::FakeServer::start().await;
        server.route("/big", 200, vec![1u8; 5000]);
        server.route_chunked("/bigchunk", vec![1u8; 5000]);
        let policy = test_policy();
        assert!(matches!(
            fetch_bytes(&policy, &server.url("/big"), 1000).await,
            Err(UpdateError::TooLarge)
        ));
        assert!(matches!(
            fetch_bytes(&policy, &server.url("/bigchunk"), 1000).await,
            Err(UpdateError::TooLarge)
        ));
    }

    #[tokio::test]
    async fn redirect_to_disallowed_host_is_refused() {
        let server = crate::update::test_support::FakeServer::start().await;
        server.redirect("/r", "http://evil.example/x");
        server.redirect("/ok", "/plain");
        server.route("/plain", 200, b"fine".to_vec());
        let policy = test_policy();
        assert!(matches!(
            fetch_bytes(&policy, &server.url("/r"), 100).await,
            Err(UpdateError::UrlRejected(_))
        ));
        assert_eq!(
            fetch_bytes(&policy, &server.url("/ok"), 100).await.unwrap(),
            b"fine"
        );
    }

    #[tokio::test]
    async fn error_status_is_reported() {
        let server = crate::update::test_support::FakeServer::start().await;
        let policy = test_policy();
        assert!(matches!(
            fetch_bytes(&policy, &server.url("/missing"), 100).await,
            Err(UpdateError::Http(404))
        ));
    }
}
