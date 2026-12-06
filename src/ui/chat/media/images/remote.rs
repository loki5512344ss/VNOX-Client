use super::MAX_REMOTE_ENCODED_BYTES;
use super::messages::{
    DNS_TIMED_OUT, DOWNLOAD_TIMED_OUT, IMAGE_EXCEEDS_LIMIT, INVALID_IMAGE_URL, INVALID_REDIRECT,
    ONLY_PUBLIC_HTTPS, PRIVATE_ADDRESS_BLOCKED, REDIRECT_NO_LOCATION, RESPONSE_EMPTY, ServerStatus,
    TOO_MANY_REDIRECTS, URL_NO_HOSTNAME,
};
use anyhow::{Context, Result, bail, ensure};
use std::{net::IpAddr, time::Duration};
/// Extract one direct HTTPS raster-image URL from ordinary message text.
pub fn image_url(body: &str) -> Option<String> {
    body.split_whitespace().find_map(|token| {
        let token = token.trim_matches(|c: char| {
            matches!(
                c,
                '<' | '>' | '"' | '\'' | '(' | ')' | '[' | ']' | ',' | ';'
            )
        });
        let url = reqwest::Url::parse(token).ok()?;
        validate_url(&url).ok()?;
        let path = url.path().to_ascii_lowercase();
        [".png", ".jpg", ".jpeg", ".webp", ".gif"]
            .iter()
            .any(|ext| path.ends_with(ext))
            .then(|| url.to_string())
    })
}

pub(in crate::ui) fn validate_url(url: &reqwest::Url) -> Result<()> {
    ensure!(
        url.scheme() == "https"
            && url.host_str().is_some()
            && url.port_or_known_default() == Some(443)
            && url.username().is_empty()
            && url.password().is_none(),
        ONLY_PUBLIC_HTTPS
    );
    if let Ok(address) = url
        .host_str()
        .unwrap_or_default()
        .trim_matches(['[', ']'])
        .parse::<IpAddr>()
    {
        ensure!(public_ip(address), PRIVATE_ADDRESS_BLOCKED);
    }
    Ok(())
}

pub(in crate::ui) fn public_ip(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            !(a == 0
                || a == 10
                || a == 127
                || a >= 224
                || (a == 100 && (64..=127).contains(&b))
                || (a == 169 && b == 254)
                || (a == 172 && (16..=31).contains(&b))
                || (a == 192 && (b == 168 || b == 0 || (b == 88 && c == 99)))
                || (a == 198 && (b == 18 || b == 19 || (b == 51 && c == 100)))
                || (a == 203 && b == 0 && c == 113))
        }
        IpAddr::V6(ip) => {
            let s = ip.segments();
            // Only native global-unicast addresses; exclude special-purpose,
            // documentation, NAT64 and transition networks conservatively.
            (s[0] & 0xe000) == 0x2000
                && !(s[0] == 0x2001 && (s[1] < 0x0200 || s[1] == 0x0db8))
                && s[0] != 0x2002
                && !(s[0] == 0x3fff && s[1] < 0x1000)
        }
    }
}

/// Download without ambient proxies, cookies or credentials. Every redirect is
/// revalidated and resolved once, then the verified addresses are pinned for TLS.
pub async fn fetch(url: &str) -> Result<Vec<u8>> {
    tokio::time::timeout(Duration::from_secs(30), fetch_inner(url))
        .await
        .context(DOWNLOAD_TIMED_OUT)?
}

pub async fn fetch_inner(url: &str) -> Result<Vec<u8>> {
    let mut url = reqwest::Url::parse(url).context(INVALID_IMAGE_URL)?;
    for redirect in 0..=3 {
        validate_url(&url)?;
        let host = url
            .host_str()
            .context(URL_NO_HOSTNAME)?
            .trim_matches(['[', ']']);
        let addresses: Vec<_> =
            tokio::time::timeout(Duration::from_secs(5), tokio::net::lookup_host((host, 443)))
                .await
                .context(DNS_TIMED_OUT)??
                .collect();
        ensure!(
            !addresses.is_empty()
                && addresses.len() <= 32
                && addresses.iter().all(|a| public_ip(a.ip())),
            PRIVATE_ADDRESS_BLOCKED
        );
        #[allow(
            deprecated,
            reason = "preserve existing ring backend; review provider migration separately"
        )]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .resolve_to_addrs(host, &addresses)
            .build()?;
        let mut response = client
            .get(url.clone())
            .header(
                reqwest::header::ACCEPT,
                "image/png,image/jpeg,image/webp,image/gif",
            )
            .send()
            .await?;
        if response.status().is_redirection() {
            ensure!(redirect < 3, TOO_MANY_REDIRECTS);
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .context(REDIRECT_NO_LOCATION)?
                .to_str()?;
            url = url.join(location).context(INVALID_REDIRECT)?;
            continue;
        }
        ensure!(
            response.status().is_success(),
            ServerStatus(response.status().to_string())
        );
        ensure!(
            response
                .content_length()
                .is_none_or(|length| length <= MAX_REMOTE_ENCODED_BYTES as u64),
            IMAGE_EXCEEDS_LIMIT
        );
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(
                bytes.len().saturating_add(chunk.len()) <= MAX_REMOTE_ENCODED_BYTES,
                IMAGE_EXCEEDS_LIMIT
            );
            bytes.extend_from_slice(&chunk);
        }
        ensure!(!bytes.is_empty(), RESPONSE_EMPTY);
        return Ok(bytes);
    }
    bail!(TOO_MANY_REDIRECTS)
}
