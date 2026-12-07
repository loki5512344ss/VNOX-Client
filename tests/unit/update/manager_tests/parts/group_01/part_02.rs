#[tokio::test]
async fn declared_size_over_the_global_limit_is_refused_at_check() {
    let fx = Fixture::new().await.unwrap();
    let manifest = sample("0.2.0", "", &"a".repeat(64), 10 * 1024 * 1024);
    fx.publish(manifest, b"").unwrap();
    assert!(matches!(
        fx.manager().check().await,
        Err(UpdateError::Manifest(_))
    ));
}

#[tokio::test]
async fn manifest_url_outside_the_allowlist_is_refused() {
    let fx = Fixture::new().await.unwrap();
    let manifest = sample("0.2.0", "http://evil.example/a", &"a".repeat(64), 10);
    fx.publish_manifest(&manifest, b"", false).unwrap();
    assert!(matches!(
        fx.manager().check().await,
        Err(UpdateError::UrlRejected(_))
    ));
}

#[tokio::test]
async fn traversal_archive_is_never_installed() {
    let fx = Fixture::new().await.unwrap();
    let evil = single("../escape", b"pwn");
    let manifest = sample(
        "0.2.0",
        "",
        &hex::encode(&Sha256::digest(&evil)),
        evil.len() as u64,
    );
    fx.publish(manifest, &evil).unwrap();
    let manager = fx.manager();
    manager.check().await.unwrap();
    manager.download().await.unwrap();
    assert!(matches!(
        manager.install().await,
        Err(UpdateError::UnsafeArchive(_))
    ));
    assert_eq!(fx.launcher().unwrap(), b"old-binary");
    assert!(!fx.dir.path().join("lib/escape").exists());
    assert!(!fx.dir.path().join("lib/releases/escape").exists());
}

#[tokio::test]
async fn install_is_deferred_during_voice_and_runs_afterwards() {
    let fx = Fixture::new().await.unwrap();
    fx.publish_good("0.2.0").unwrap();
    let manager = fx.manager();
    manager.check().await.unwrap();
    manager.download().await.unwrap();

    manager.set_voice_active(true);
    assert_eq!(
        manager.install().await.unwrap(),
        InstallOutcome::Deferred {
            version: "0.2.0".into()
        }
    );
    assert_eq!(fx.launcher().unwrap(), b"old-binary");
    assert!(matches!(
        manager.status().phase,
        UpdatePhase::InstallDeferred { .. }
    ));
    // The call is still going: nothing happens.
    assert!(manager.run_deferred().await.is_none());
    assert_eq!(fx.launcher().unwrap(), b"old-binary");

    manager.set_voice_active(false);
    let outcome = manager.run_deferred().await.unwrap().unwrap();
    assert_eq!(
        outcome,
        InstallOutcome::Installed {
            version: "0.2.0".into()
        }
    );
    assert_eq!(fx.launcher().unwrap(), b"new-binary");
    assert!(manager.run_deferred().await.is_none());
}

#[tokio::test]
async fn auto_pass_downloads_but_does_not_install() {
    let fx = Fixture::new().await.unwrap();
    fx.publish_good("0.2.0").unwrap();
    let manager = fx.manager();
    manager.auto_pass().await;
    assert!(matches!(manager.status().phase, UpdatePhase::Ready { .. }));
    assert_eq!(fx.launcher().unwrap(), b"old-binary");
}

#[tokio::test]
async fn auto_pass_does_nothing_when_disabled() {
    let fx = Fixture::new().await.unwrap();
    fx.publish_good("0.2.0").unwrap();
    let manager = fx.manager();
    manager.set_auto_update(false).unwrap();
    manager.auto_pass().await;
    assert_eq!(manager.status().phase, UpdatePhase::Idle);
    assert!(fx.server.hits().is_empty());
    // The choice survives a restart.
    assert!(!fx.manager().auto_update());
}

#[tokio::test]
async fn startup_installs_a_staged_download_when_auto_is_on() {
    let fx = Fixture::new().await.unwrap();
    fx.publish_good("0.2.0").unwrap();
    fx.manager().auto_pass().await;

    // "Restart": a new manager finds the verified download on disk.
    let second = fx.manager();
    assert!(!second.startup().await);
    assert_eq!(fx.launcher().unwrap(), b"new-binary");
}

#[tokio::test]
async fn startup_keeps_the_download_ready_when_auto_is_off() {
    let fx = Fixture::new().await.unwrap();
    fx.publish_good("0.2.0").unwrap();
    fx.manager().auto_pass().await;
    let second = fx.manager();
    second.set_auto_update(false).unwrap();
    second.startup().await;
    assert_eq!(fx.launcher().unwrap(), b"old-binary");
    assert!(matches!(second.status().phase, UpdatePhase::Ready { .. }));
}

#[tokio::test]
async fn tampered_staged_download_is_discarded_on_restore() {
    let fx = Fixture::new().await.unwrap();
    fx.publish_good("0.2.0").unwrap();
    fx.manager().auto_pass().await;
    std::fs::write(fx.dir.path().join("dl/0.2.0/artifact.tar.gz"), b"tampered").unwrap();
    let second = fx.manager();
    assert!(second.restore_staged().is_none());
    assert!(!fx.dir.path().join("dl/0.2.0").exists());
    assert!(matches!(
        second.install().await,
        Err(UpdateError::NothingDownloaded)
    ));
}

#[tokio::test]
async fn central_source_is_advisory_only() {
    struct Central;
    impl CentralVersionSource for Central {
        fn latest_version(
            &self,
        ) -> std::pin::Pin<
            Box<dyn std::future::Future<Output = Result<Option<String>, UpdateError>> + Send + '_>,
        > {
            Box::pin(async { Ok(Some("9.9.9".to_string())) })
        }
    }
    let fx = Fixture::new().await.unwrap();
    fx.publish_good("0.1.0").unwrap();
    let manager = UpdateManager::new(
        fx.config(),
        Some(Arc::new(Central)),
        fx.dir.path().join("u.json"),
    );
    assert_eq!(manager.check().await.unwrap(), UpdatePhase::UpToDate);
    assert_eq!(manager.status().central_latest.as_deref(), Some("9.9.9"));
}

#[test]
fn exposes_client_and_protocol_versions() {
    assert_eq!(CLIENT_VERSION, env!("CARGO_PKG_VERSION"));
    assert_eq!(LNEX_PROTOCOL, crate::proto::payloads::LNEX_VERSION);
}
