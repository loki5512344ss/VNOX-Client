//! Downloading and staging a verified archive.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::config::{ARCHIVE_FILE, MANIFEST_FILE, SIGNATURE_FILE};
use super::{UpdateManager, UpdatePhase};
use crate::update::UpdateError;
use crate::update::download::http;
use crate::update::feed::manifest::Artifact;
use crate::util::encoding::hex;

impl UpdateManager {
    /// Step 2: downloads and verifies the archive found by [`check`](Self::check).
    pub async fn download(&self) -> Result<UpdatePhase, UpdateError> {
        let _guard = self.busy.lock().await;
        let (version, artifact, manifest_bytes, signature) = {
            let inner = self.lock();
            match &inner.candidate {
                Some(c) => (
                    c.version.clone(),
                    c.artifact.clone(),
                    c.manifest_bytes.clone(),
                    c.signature.clone(),
                ),
                None => {
                    drop(inner);
                    return self.fail(UpdateError::NothingDownloaded);
                }
            }
        };
        self.set_phase(UpdatePhase::Downloading {
            version: version.clone(),
        });
        match self
            .download_inner(&version, &artifact, &manifest_bytes, &signature)
            .await
        {
            Ok(dir) => {
                let mut inner = self.lock();
                inner.staged = Some((version.clone(), dir));
                inner.phase = UpdatePhase::Ready { version };
                Ok(inner.phase.clone())
            }
            Err(error) => self.fail(error),
        }
    }

    async fn download_inner(
        &self,
        version: &str,
        artifact: &Artifact,
        manifest_bytes: &[u8],
        signature: &[u8],
    ) -> Result<PathBuf, UpdateError> {
        let dir = self.cfg.layout.downloads_dir.join(version);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(UpdateError::io)?;
        let partial = dir.join(format!("{ARCHIVE_FILE}.part"));
        let result = self.fetch_archive(artifact, &partial).await;
        if let Err(error) = result {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(error);
        }
        std::fs::write(dir.join(MANIFEST_FILE), manifest_bytes).map_err(UpdateError::io)?;
        std::fs::write(dir.join(SIGNATURE_FILE), signature).map_err(UpdateError::io)?;
        std::fs::rename(&partial, dir.join(ARCHIVE_FILE)).map_err(UpdateError::io)?;
        Ok(dir)
    }

    async fn fetch_archive(&self, artifact: &Artifact, partial: &Path) -> Result<(), UpdateError> {
        let mut file = std::fs::File::create(partial).map_err(UpdateError::io)?;
        let mut hasher = Sha256::new();
        let mut total = 0u64;
        http::fetch(&self.cfg.http, &artifact.url, artifact.size, &mut |chunk| {
            hasher.update(chunk);
            total += chunk.len() as u64;
            std::io::Write::write_all(&mut file, chunk).map_err(UpdateError::io)
        })
        .await?;
        file.sync_all().map_err(UpdateError::io)?;
        if total != artifact.size {
            return Err(UpdateError::SizeMismatch);
        }
        if hex::encode(&hasher.finalize()) != artifact.sha256 {
            return Err(UpdateError::HashMismatch);
        }
        Ok(())
    }
}
