//! Public Central avatar fetching, without credentials or redirects.
use std::{
    cell::RefCell,
    collections::HashMap,
    time::{Duration, Instant},
};
const RETRY_AFTER: Duration = Duration::from_secs(30);
fn retry_due(failed_at: Instant) -> bool {
    failed_at.elapsed() >= RETRY_AFTER
}
enum CachedAvatar {
    Pending,
    Ready(slint::Image),
    Failed(Instant),
}
thread_local! { static CACHE: RefCell<HashMap<String, CachedAvatar>> = RefCell::new(HashMap::new()); }
pub fn url(path: &str) -> Option<String> {
    let path = path
        .strip_prefix(crate::net::account::CENTRAL_ORIGIN)
        .unwrap_or(path);
    (path.len() <= 256
        && path.starts_with("/v1/avatars/")
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/-".contains(&b)))
    .then(|| format!("{}{path}", crate::net::account::CENTRAL_ORIGIN))
}
/// Poll from the UI bridge; failed requests retry after a bounded cooldown.
pub fn image(path: &str) -> slint::Image {
    let Some(url) = url(path) else {
        return slint::Image::default();
    };
    let cached = CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        match cache.get(&url) {
            Some(CachedAvatar::Ready(image)) => return Some(image.clone()),
            Some(CachedAvatar::Pending) => return Some(slint::Image::default()),
            Some(CachedAvatar::Failed(at)) if !retry_due(*at) => {
                return Some(slint::Image::default());
            }
            Some(CachedAvatar::Failed(_)) => {}
            None if cache.len() >= 256 => return Some(slint::Image::default()),
            None => {}
        }
        cache.insert(url.clone(), CachedAvatar::Pending);
        None
    });
    if let Some(image) = cached {
        return image;
    }
    let _ = slint::spawn_local(async move {
        let request = url.clone();
        if let Ok(Ok((w, h, rgba))) = tokio::spawn(async move { fetch(&request).await }).await {
            let buffer =
                slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&rgba, w, h);
            CACHE.with(|c| {
                c.borrow_mut()
                    .insert(url, CachedAvatar::Ready(slint::Image::from_rgba8(buffer)))
            });
        } else {
            CACHE.with(|cache| {
                cache
                    .borrow_mut()
                    .insert(url, CachedAvatar::Failed(Instant::now()))
            });
        }
    });
    slint::Image::default()
}
async fn fetch(url: &str) -> anyhow::Result<(u32, u32, Vec<u8>)> {
    anyhow::ensure!(
        self::url(url).as_deref() == Some(url),
        "invalid avatar origin"
    );
    static REQUESTS: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    let _permit = REQUESTS
        .get_or_init(|| tokio::sync::Semaphore::new(4))
        .acquire()
        .await?;
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .user_agent("VNOX-Desktop/0.1")
        .no_proxy()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(10))
        .build()?;
    let mut response = client.get(url).send().await?.error_for_status()?;
    anyhow::ensure!(
        response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.split(';').next() == Some("image/png")),
        "expected PNG"
    );
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        anyhow::ensure!(bytes.len() + chunk.len() <= 1024 * 1024, "avatar too large");
        bytes.extend_from_slice(&chunk);
    }
    tokio::task::spawn_blocking(move || {
        let mut reader =
            image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Png);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(512);
        limits.max_image_height = Some(512);
        limits.max_alloc = Some(4 * 1024 * 1024);
        reader.limits(limits);
        let image = reader.decode()?.to_rgba8();
        Ok((image.width(), image.height(), image.into_raw()))
    })
    .await?
}
#[cfg(test)]
mod tests {
    #[test]
    fn transient_failure_retries_only_after_cooldown() {
        assert!(!super::retry_due(std::time::Instant::now()));
        assert!(super::retry_due(
            std::time::Instant::now() - std::time::Duration::from_secs(31)
        ));
    }
    #[test]
    fn only_same_origin_public_paths() {
        assert!(super::url("/v1/avatars/default/abc-123").is_some());
        for path in [
            "https://github.com/x",
            "//evil/v1/avatars/x",
            "/v1/avatars/../x",
            "/v1/avatars/x?token=s",
            "https://central.loki-code.dev.evil/v1/avatars/x",
        ] {
            assert!(super::url(path).is_none());
        }
    }
}
