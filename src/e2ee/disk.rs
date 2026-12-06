//! Encrypted, bounded snapshots. The advisory lock is held for the store lifetime.

use std::{
    cell::Cell,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, anyhow, ensure};
use chacha20poly1305::{
    ChaCha20Poly1305, KeyInit, Nonce,
    aead::{Aead, Payload},
};
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::identity::Identity;
use crate::util::encoding::hex;

const MAGIC: &[u8] = b"VNOX-OLM-SNAPSHOT-v1\0";
pub(super) const MAX_SNAPSHOT: usize = 32 * 1024 * 1024;

pub(super) struct Disk {
    path: PathBuf,
    key: Zeroizing<[u8; 32]>,
    _lock: File,
    pub poisoned: Cell<bool>,
    #[cfg(test)]
    pub fault: std::cell::Cell<Option<SyncPoint>>,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SyncPoint {
    AfterRename,
    RecoveryFile,
    RecoveryDirectory,
}

impl Disk {
    pub fn open(path: &Path, identity: &Identity, scope: &str) -> Result<Self> {
        ensure!(
            !scope.is_empty() && scope.len() <= 4096,
            "invalid store scope"
        );
        let signing = identity
            .signing_key()
            .ok_or_else(|| anyhow!("unlocked AUTH identity required"))?;
        ensure!(
            hex::encode(&signing.verifying_key().to_bytes()) == identity.pubkey_hex,
            "AUTH identity key mismatch"
        );
        let mut key = Zeroizing::new([0; 32]);
        Hkdf::<Sha256>::new(
            Some(b"VNOX-OLM-STORE-v1\0"),
            &*Zeroizing::new(signing.to_bytes()),
        )
        .expand(scope.as_bytes(), &mut *key)
        .context("derive store key")?;
        let path = std::path::absolute(path)?;
        let parent = path
            .parent()
            .ok_or_else(|| anyhow!("store requires parent directory"))?;
        create_private_directories(parent)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
        }
        let mut lock_name = path.as_os_str().to_os_string();
        lock_name.push(".lock");
        let lock_path = PathBuf::from(lock_name);
        reject_symlink(&lock_path)?;
        let mut options = OpenOptions::new();
        options.create(true).truncate(false).read(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let lock = options.open(&lock_path).context("open Olm store lock")?;
        lock.try_lock()
            .context("Olm store is already locked by another writer")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            lock.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        Ok(Self {
            path,
            key,
            _lock: lock,
            poisoned: Cell::new(false),
            #[cfg(test)]
            fault: std::cell::Cell::new(None),
        })
    }

    pub fn read(&self) -> Result<Option<Zeroizing<Vec<u8>>>> {
        reject_symlink(&self.path)?;
        let mut file = match OpenOptions::new()
            .read(true)
            .write(cfg!(windows))
            .open(&self.path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error).context("open Olm snapshot"),
        };
        ensure!(
            file.metadata()?.is_file(),
            "Olm snapshot is not a regular file"
        );
        let mut bytes = Vec::new();
        (&mut file)
            .take(u64::try_from(MAX_SNAPSHOT + 1)?)
            .read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() <= MAX_SNAPSHOT,
            "Olm snapshot exceeds size limit"
        );
        ensure!(
            bytes.len() >= MAGIC.len() + 12 + 16 && bytes.starts_with(MAGIC),
            "invalid Olm snapshot header"
        );
        let cipher = ChaCha20Poly1305::new_from_slice(&*self.key)
            .map_err(|_| anyhow!("invalid store key"))?;
        let nonce = Nonce::try_from(&bytes[MAGIC.len()..MAGIC.len() + 12])
            .map_err(|_| anyhow!("invalid store nonce"))?;
        let plaintext = cipher
            .decrypt(
                &nonce,
                Payload {
                    msg: &bytes[MAGIC.len() + 12..],
                    aad: MAGIC,
                },
            )
            .map_err(|_| anyhow!("could not authenticate Olm snapshot; refusing reset"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        // The lifetime writer lock is already held. A visible snapshot may be
        // the result of an earlier rename whose directory sync failed. Reading
        // and authenticating it is not sufficient to make its state ACK/send-safe.
        #[cfg(test)]
        self.check_fault(SyncPoint::RecoveryFile)?;
        file.sync_all().context("recover Olm snapshot durability")?;
        #[cfg(test)]
        self.check_fault(SyncPoint::RecoveryDirectory)?;
        #[cfg(unix)]
        File::open(
            self.path
                .parent()
                .ok_or_else(|| anyhow!("missing store parent"))?,
        )?
        .sync_all()
        .context("recover Olm snapshot directory durability")?;
        // Windows has no portable unprivileged directory-fsync contract. Republish
        // the authenticated state with the same write-through namespace primitive
        // used for commits; do not return any state on a recovery failure.
        #[cfg(windows)]
        self.write(&plaintext)
            .context("recover Olm snapshot by durable replacement")?;
        Ok(Some(Zeroizing::new(plaintext)))
    }

    /// Any error poisons this handle, including an ambiguous post-rename fsync error.
    pub fn persist(&self, plaintext: &[u8]) -> Result<()> {
        ensure!(
            !self.poisoned.get(),
            "Olm store is poisoned; reopen required"
        );
        let result = self.write(plaintext);
        if result.is_err() {
            self.poisoned.set(true);
        }
        result
    }

    fn write(&self, plaintext: &[u8]) -> Result<()> {
        ensure!(
            plaintext.len() <= MAX_SNAPSHOT - MAGIC.len() - 12 - 16,
            "Olm snapshot capacity reached"
        );
        let nonce: [u8; 12] = rand::random();
        let cipher = ChaCha20Poly1305::new_from_slice(&*self.key)
            .map_err(|_| anyhow!("invalid store key"))?;
        let ciphertext = cipher
            .encrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: plaintext,
                    aad: MAGIC,
                },
            )
            .map_err(|_| anyhow!("could not encrypt Olm snapshot"))?;
        let parent = self
            .path
            .parent()
            .ok_or_else(|| anyhow!("missing store parent"))?;
        reject_symlink(&self.path)?;
        let temp_path = parent.join(format!(".olm-{}.tmp", uuid::Uuid::new_v4()));
        let result = (|| -> Result<()> {
            let mut options = OpenOptions::new();
            options.create_new(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options
                .open(&temp_path)
                .context("create Olm snapshot temporary file")?;
            file.write_all(MAGIC)?;
            file.write_all(&nonce)?;
            file.write_all(&ciphertext)?;
            file.sync_all().context("fsync Olm snapshot")?;
            replace_snapshot(&temp_path, &self.path)?;
            #[cfg(test)]
            self.check_fault(SyncPoint::AfterRename)?;
            #[cfg(unix)]
            File::open(parent)?
                .sync_all()
                .context("fsync Olm snapshot directory")?;
            Ok(())
        })();
        if result.is_err() {
            match fs::remove_file(&temp_path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => {} // Only encrypted bytes; retain the original persistence error.
            }
        }
        result
    }

    #[cfg(test)]
    pub fn check_fault(&self, point: SyncPoint) -> Result<()> {
        if self.fault.get() == Some(point) {
            self.fault.set(None);
            anyhow::bail!("injected {point:?} failure");
        }
        Ok(())
    }
}

#[cfg(unix)]
fn create_private_directories(parent: &Path) -> Result<()> {
    let mut missing = Vec::new();
    let mut current = parent;
    while !current.try_exists()? {
        missing.push(current.to_path_buf());
        current = current
            .parent()
            .ok_or_else(|| anyhow!("store requires an existing ancestor directory"))?;
    }
    for directory in missing.iter().rev() {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(directory) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                ensure!(directory.is_dir(), "Olm store ancestor is not a directory");
            }
            Err(error) => return Err(error).context("create private Olm store directory"),
        }
        File::open(directory)?.sync_all()?;
        File::open(
            directory
                .parent()
                .ok_or_else(|| anyhow!("missing directory parent"))?,
        )?
        .sync_all()
        .context("fsync new Olm store directory entry")?;
    }
    Ok(())
}

#[cfg(unix)]
fn replace_snapshot(from: &Path, to: &Path) -> Result<()> {
    fs::rename(from, to).context("replace Olm snapshot")
}

#[cfg(windows)]
fn replace_snapshot(from: &Path, to: &Path) -> Result<()> {
    windows_move(from, to, true).context("write-through replace Olm snapshot")
}

#[cfg(windows)]
fn create_private_directories(parent: &Path) -> Result<()> {
    let mut missing = Vec::new();
    let mut current = parent;
    while !current.try_exists()? {
        missing.push(current.to_path_buf());
        current = current
            .parent()
            .ok_or_else(|| anyhow!("missing store ancestor"))?;
    }
    for directory in missing.iter().rev() {
        let stage = directory
            .parent()
            .ok_or_else(|| anyhow!("missing store parent"))?
            .join(format!(".olm-dir-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&stage).context("stage Olm directory")?;
        if let Err(error) = windows_move(&stage, directory, false) {
            let _ = fs::remove_dir(&stage);
            return Err(error).context("write-through publish Olm directory");
        }
    }
    Ok(())
}

// All moves stay in one directory/volume. Never allow a copy/delete fallback,
// delayed rename or a non-write-through fallback. Backup-semantics directory
// handles are not assumed to support FlushFileBuffers. See round-1 report sources.
#[cfg(windows)]
fn windows_move(from: &Path, to: &Path, replace: bool) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };
    let from = fs::canonicalize(from)?;
    let to_parent = fs::canonicalize(to.parent().ok_or_else(|| anyhow!("missing move parent"))?)?;
    ensure!(
        from.parent() == Some(to_parent.as_path()),
        "Olm replacement must stay in one directory"
    );
    let to = to_parent.join(
        to.file_name()
            .ok_or_else(|| anyhow!("missing move filename"))?,
    );
    let wide = |path: &Path| -> Result<Vec<u16>> {
        let mut value: Vec<u16> = path.as_os_str().encode_wide().collect();
        ensure!(!value.contains(&0), "NUL in Olm store path");
        value.push(0);
        Ok(value)
    };
    let source = wide(&from)?;
    let destination = wide(&to)?;
    let flags = MOVEFILE_WRITE_THROUGH
        | if replace {
            MOVEFILE_REPLACE_EXISTING
        } else {
            0
        };
    // SAFETY: Both buffers contain valid NUL-terminated UTF-16 paths and live
    // throughout the synchronous call. Flags are documented MoveFileEx flags.
    if unsafe { MoveFileExW(source.as_ptr(), destination.as_ptr(), flags) } == 0 {
        return Err(std::io::Error::last_os_error()).context("MoveFileExW");
    }
    Ok(())
}

#[cfg(not(any(unix, windows)))]
compile_error!("Olm snapshot durability is implemented only for Unix and Windows");

fn reject_symlink(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => ensure!(
            !metadata.file_type().is_symlink(),
            "Olm store path must not be a symlink"
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error).context("inspect Olm store path"),
    }
    Ok(())
}
