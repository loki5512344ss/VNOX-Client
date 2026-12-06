//! Platform-specific private directory creation and durable replacement.

use anyhow::{Context, Result, anyhow, ensure};
#[cfg(unix)]
use std::fs::File;
use std::{fs, path::Path};

#[cfg(unix)]
pub(super) fn create_private_directories(parent: &Path) -> Result<()> {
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
pub(super) fn replace_snapshot(from: &Path, to: &Path) -> Result<()> {
    fs::rename(from, to).context("replace Olm snapshot")
}

#[cfg(windows)]
pub(super) fn replace_snapshot(from: &Path, to: &Path) -> Result<()> {
    windows_move(from, to, true).context("write-through replace Olm snapshot")
}

#[cfg(windows)]
pub(super) fn create_private_directories(parent: &Path) -> Result<()> {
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
