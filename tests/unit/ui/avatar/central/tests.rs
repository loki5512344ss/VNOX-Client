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
