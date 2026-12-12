use super::{Duration, HttpPolicy, UpdateError, Url, fetch_bytes};

fn test_policy() -> HttpPolicy {
    HttpPolicy {
        allowed_hosts: vec!["127.0.0.1".into(), "github.com".into()],
        require_https: false,
        max_redirects: 3,
        connect_timeout: Duration::from_secs(2),
        read_timeout: Duration::from_secs(2),
    }
}

#[test]
fn production_policy_rejects_http_and_foreign_hosts() {
    let policy = HttpPolicy::production();
    assert!(Url::parse("https://api.github.com/a/b", &policy).is_ok());
    assert!(Url::parse("https://github.com/a/b", &policy).is_ok());
    assert!(Url::parse("https://objects.githubusercontent.com/a/b", &policy).is_ok());
    assert!(Url::parse("http://github.com/a", &policy).is_err());
    assert!(Url::parse("https://evil.example/a", &policy).is_err());
    assert!(Url::parse("https://github.com.evil.example/a", &policy).is_err());
    assert!(Url::parse("https://github.com@evil.example/a", &policy).is_err());
    assert!(Url::parse("ftp://github.com/a", &policy).is_err());
    assert!(Url::parse("https://GITHUB.com/a", &policy).is_ok());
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
