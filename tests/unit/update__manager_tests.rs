// Integration tests for the update flow against a local fake release server.

use std::sync::Arc;
use std::time::Duration;

use crate::util::encoding::hex;
use sha2::{Digest, Sha256};

use super::download::archive::{BINARY_NAME, test_archives::single};
use super::feed::CentralVersionSource;
use super::download::http::url::HttpPolicy;
use super::feed::keys::test_keys::{public, sign};
use super::install::layout::{Activation, Layout};
use super::install::manager::{InstallOutcome, UpdateManager, UpdatePhase};
use super::install::manager::config::UpdateConfig;
use super::feed::manifest::{Manifest, test_support::sample};
use super::test_support::FakeServer;
use super::{CLIENT_VERSION, LNEX_PROTOCOL, RELEASE_REPO, UpdateError};

const API: &str = "/api/v1/repos/boba/VNOX-Client/releases/latest";

struct Fixture {
    server: FakeServer,
    dir: tempfile::TempDir,
    archive: Vec<u8>,
}

impl Fixture {
    async fn new() -> anyhow::Result<Self> {
        let fixture = Fixture {
            server: FakeServer::start().await,
            dir: tempfile::tempdir()?,
            archive: single(BINARY_NAME, b"new-binary"),
        };
        // The installed client: a launcher symlink to an old release binary.
        let old = fixture.dir.path().join("lib/releases/old");
        std::fs::create_dir_all(&old)?;
        std::fs::write(old.join(BINARY_NAME), b"old-binary")?;
        std::fs::create_dir_all(fixture.dir.path().join("bin"))?;
        std::os::unix::fs::symlink(
            old.join(BINARY_NAME),
            fixture.dir.path().join("bin/vnox-client"),
        )?;
        Ok(fixture)
    }

    fn launcher(&self) -> anyhow::Result<Vec<u8>> {
        Ok(std::fs::read(self.dir.path().join("bin/vnox-client"))?)
    }

    /// Publishes a signed release whose artifact is served by the fake server.
    fn publish(&self, mut manifest: Manifest, archive: &[u8]) -> anyhow::Result<()> {
        manifest.artifacts[0].url = self.server.url("/artifact");
        self.publish_manifest(&manifest, archive, false)
    }

    fn publish_manifest(
        &self,
        manifest: &Manifest,
        archive: &[u8],
        wrong_key: bool,
    ) -> anyhow::Result<()> {
        let bytes = serde_json::to_vec(manifest)?;
        let signature = if wrong_key {
            use ed25519_dalek::Signer;
            ed25519_dalek::SigningKey::from_bytes(&[1u8; 32])
                .sign(&bytes)
                .to_bytes()
                .to_vec()
        } else {
            sign(&bytes)
        };
        let release = serde_json::json!({
            "tag_name": format!("v{}", manifest.version),
            "assets": [
                {"name": "manifest.json", "browser_download_url": self.server.url("/manifest.json")},
                {"name": "manifest.json.sig", "browser_download_url": self.server.url("/manifest.json.sig")},
            ],
        });
        self.server.route(API, 200, serde_json::to_vec(&release)?);
        self.server.route("/manifest.json", 200, bytes);
        self.server.route("/manifest.json.sig", 200, signature);
        self.server.route("/artifact", 200, archive.to_vec());
        Ok(())
    }

    /// Publishes the fixture archive with a correct hash and size.
    fn publish_good(&self, version: &str) -> anyhow::Result<()> {
        let manifest = sample(
            version,
            "",
            &hex::encode(&Sha256::digest(&self.archive)),
            self.archive.len() as u64,
        );
        self.publish(manifest, &self.archive.clone())
    }

    fn config(&self) -> UpdateConfig {
        UpdateConfig {
            api_base: self.server.url(""),
            repo: RELEASE_REPO.into(),
            channel: "stable".into(),
            public_keys: vec![public()],
            http: HttpPolicy {
                allowed_hosts: vec!["127.0.0.1".into()],
                require_https: false,
                max_redirects: 2,
                connect_timeout: Duration::from_secs(3),
                read_timeout: Duration::from_secs(3),
            },
            layout: Layout {
                releases_dir: self.dir.path().join("lib/releases"),
                launcher: self.dir.path().join("bin/vnox-client"),
                downloads_dir: self.dir.path().join("dl"),
                activation: Activation::SwapLink,
            },
            installed_version: "0.1.0".into(),
            os: std::env::consts::OS.into(),
            arch: std::env::consts::ARCH.into(),
            max_artifact_bytes: 1024 * 1024,
            max_binary_bytes: 1024 * 1024,
        }
    }

    fn manager(&self) -> Arc<UpdateManager> {
        UpdateManager::new(self.config(), None, self.dir.path().join("update.json"))
    }
}

#[tokio::test]
async fn full_flow_installs_then_rolls_back() {
    let fx = Fixture::new().await.unwrap();
    fx.publish_good("0.2.0").unwrap();
    let manager = fx.manager();

    assert_eq!(
        manager.check().await.unwrap(),
        UpdatePhase::Available {
            version: "0.2.0".into()
        }
    );
    // Checking alone downloads nothing.
    assert!(!fx.server.hits().contains(&"/artifact".to_string()));
    manager.download().await.unwrap();
    assert_eq!(fx.launcher().unwrap(), b"old-binary");
    assert_eq!(
        manager.install().await.unwrap(),
        InstallOutcome::Installed {
            version: "0.2.0".into()
        }
    );
    assert_eq!(fx.launcher().unwrap(), b"new-binary");
    assert!(matches!(
        manager.status().phase,
        UpdatePhase::Installed { .. }
    ));

    manager.rollback().unwrap();
    assert_eq!(fx.launcher().unwrap(), b"old-binary");
}

#[tokio::test]
async fn bad_or_tampered_signature_is_rejected() {
    let fx = Fixture::new().await.unwrap();
    let manifest = sample("0.2.0", &fx.server.url("/artifact"), &"a".repeat(64), 10);
    fx.publish_manifest(&manifest, &fx.archive, true).unwrap();
    let manager = fx.manager();
    assert!(matches!(
        manager.check().await,
        Err(UpdateError::BadSignature)
    ));
    assert!(matches!(manager.status().phase, UpdatePhase::Error(_)));

    // Valid signature, but the manifest bytes served were modified afterwards.
    fx.publish_good("0.2.0").unwrap();
    let mut bytes = serde_json::to_vec(&sample("0.2.0", "x", "y", 1)).unwrap();
    bytes.push(b' ');
    fx.server.route("/manifest.json", 200, bytes);
    assert!(matches!(
        manager.check().await,
        Err(UpdateError::BadSignature)
    ));
}

#[tokio::test]
async fn placeholder_key_disables_updates() {
    let fx = Fixture::new().await.unwrap();
    fx.publish_good("0.2.0").unwrap();
    let mut cfg = fx.config();
    cfg.public_keys = vec![[0u8; 32]];
    let manager = UpdateManager::new(cfg, None, fx.dir.path().join("u.json"));
    assert!(matches!(
        manager.check().await,
        Err(UpdateError::NoReleaseKey)
    ));
}

#[tokio::test]
async fn downgrade_is_rejected_and_same_version_is_up_to_date() {
    let fx = Fixture::new().await.unwrap();
    let manager = fx.manager();
    fx.publish_good("0.0.9").unwrap();
    assert!(matches!(
        manager.check().await,
        Err(UpdateError::Downgrade { .. })
    ));
    fx.publish_good("0.1.0").unwrap();
    assert_eq!(manager.check().await.unwrap(), UpdatePhase::UpToDate);
    assert!(matches!(
        manager.download().await,
        Err(UpdateError::NothingDownloaded)
    ));
}

#[tokio::test]
async fn old_client_below_min_version_must_reinstall() {
    let fx = Fixture::new().await.unwrap();
    let mut manifest = sample("0.5.0", "", &"a".repeat(64), 10);
    manifest.min_version = "0.3.0".into();
    manifest.artifacts[0].url = fx.server.url("/artifact");
    fx.publish_manifest(&manifest, b"", false).unwrap();
    assert_eq!(
        fx.manager().check().await.unwrap(),
        UpdatePhase::ManualInstallRequired {
            version: "0.5.0".into()
        }
    );
}

#[tokio::test]
async fn hash_mismatch_discards_the_download() {
    let fx = Fixture::new().await.unwrap();
    let manifest = sample("0.2.0", "", &"0".repeat(64), fx.archive.len() as u64);
    fx.publish(manifest, &fx.archive.clone()).unwrap();
    let manager = fx.manager();
    manager.check().await.unwrap();
    assert!(matches!(
        manager.download().await,
        Err(UpdateError::HashMismatch)
    ));
    assert!(!fx.dir.path().join("dl/0.2.0").exists());
    assert_eq!(fx.launcher().unwrap(), b"old-binary");
}

#[tokio::test]
async fn download_larger_than_declared_size_is_aborted() {
    let fx = Fixture::new().await.unwrap();
    let big = vec![7u8; 5000];
    let manifest = sample("0.2.0", "", &hex::encode(&Sha256::digest(&big)), 100);
    fx.publish(manifest, &big).unwrap();
    let manager = fx.manager();
    manager.check().await.unwrap();
    assert!(matches!(
        manager.download().await,
        Err(UpdateError::TooLarge)
    ));
    assert!(!fx.dir.path().join("dl/0.2.0").exists());
}

#[tokio::test]
async fn short_download_is_a_size_mismatch() {
    let fx = Fixture::new().await.unwrap();
    let small = vec![7u8; 50];
    let manifest = sample("0.2.0", "", &hex::encode(&Sha256::digest(&small)), 100);
    fx.publish(manifest, &small).unwrap();
    let manager = fx.manager();
    manager.check().await.unwrap();
    assert!(matches!(
        manager.download().await,
        Err(UpdateError::SizeMismatch)
    ));
}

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
