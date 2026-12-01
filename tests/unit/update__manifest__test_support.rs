
use super::{Artifact, Manifest, PRODUCT, SCHEMA};

pub(crate) fn sample(version: &str, url: &str, sha256: &str, size: u64) -> Manifest {
    Manifest {
        schema: SCHEMA,
        product: PRODUCT.into(),
        version: version.into(),
        channel: "stable".into(),
        min_version: "0.1.0".into(),
        published_at: "2026-11-01T00:00:00Z".into(),
        artifacts: vec![Artifact {
            name: "artifact".into(),
            platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            url: url.into(),
            sha256: sha256.into(),
            size,
        }],
    }
}
