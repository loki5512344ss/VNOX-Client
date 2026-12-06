//! Safe extraction of a release archive.
//!
//! A release archive is a `.tar.gz` (Linux) or `.zip` (Windows) as built by the release CI: an
//! optional single wrapper directory holding the client binary plus `LICENSE` and `README.md`.
//! Nothing is unpacked by the archive libraries themselves: the one expected binary is read
//! through a size limit and written by us to a path we chose, the other known files are skipped,
//! and anything else (other names, `..`, absolute paths, deeper nesting, links, devices) makes
//! the whole archive rejected.

use std::io::{Read, Write};
use std::path::Path;

use flate2::read::GzDecoder;
use tar::{Archive, EntryType};

use super::super::UpdateError;

/// Name of the client binary inside the archive and in a release directory.
pub const BINARY_NAME: &str = if cfg!(windows) {
    "vnox-client.exe"
} else {
    "vnox-client"
};

/// Files besides the binary that a release archive may carry.
const EXTRA_FILES: [&str; 2] = ["LICENSE", "README.md"];

/// Archives with more entries than this are refused.
const MAX_ENTRIES: usize = 16;

/// Slack allowed on top of the binary size for the other files of an archive.
const EXTRA_BUDGET: u64 = 8 * 1024 * 1024;

#[derive(PartialEq, Eq)]
enum Kind {
    Binary,
    Ignored,
    Directory,
}

/// Tracks the layout (flat or one wrapper directory) while entries are checked.
#[derive(Default)]
struct Layout {
    wrapper: Option<String>,
    flat_seen: bool,
}

impl Layout {
    fn classify(&mut self, raw: &str, is_dir: bool, expected: &str) -> Result<Kind, UpdateError> {
        let bad = |why: &str| UpdateError::UnsafeArchive(format!("{why}: {raw}"));
        if raw.contains(['\\', ':', '\0']) || raw.starts_with('/') {
            return Err(bad("unsafe path"));
        }
        let parts: Vec<&str> = raw
            .split('/')
            .filter(|p| !p.is_empty() && *p != ".")
            .collect();
        if parts.contains(&"..") {
            return Err(bad("path traversal"));
        }
        let wrapper_ok = |this: &mut Layout, name: &str| -> Result<(), UpdateError> {
            match &this.wrapper {
                Some(existing) if existing != name => Err(bad("several top-level directories")),
                Some(_) => Ok(()),
                None if this.flat_seen => Err(bad("mixed layout")),
                None => {
                    this.wrapper = Some(name.to_string());
                    Ok(())
                }
            }
        };
        let file_kind = |name: &str| -> Result<Kind, UpdateError> {
            if name == expected {
                Ok(Kind::Binary)
            } else if EXTRA_FILES.contains(&name) {
                Ok(Kind::Ignored)
            } else {
                Err(bad("unexpected file"))
            }
        };
        match (parts.as_slice(), is_dir) {
            ([], true) => Ok(Kind::Directory),
            ([dir], true) => {
                wrapper_ok(self, dir)?;
                Ok(Kind::Directory)
            }
            ([name], false) => {
                if self.wrapper.is_some() {
                    return Err(bad("mixed layout"));
                }
                self.flat_seen = true;
                file_kind(name)
            }
            ([dir, name], false) => {
                wrapper_ok(self, dir)?;
                file_kind(name)
            }
            _ => Err(bad("unexpected entry")),
        }
    }
}

/// Extracts the expected binary from `archive` (`.zip` or tar.gz, told apart by content) into
/// `dest` (created new, executable on Unix). Returns the number of bytes written. The binary is
/// limited to `max_binary_bytes`.
pub fn extract_binary(
    archive: &Path,
    expected_name: &str,
    dest: &Path,
    max_binary_bytes: u64,
) -> Result<u64, UpdateError> {
    let mut magic = [0u8; 2];
    std::fs::File::open(archive)
        .and_then(|mut f| f.read_exact(&mut magic))
        .map_err(|_| UpdateError::UnsafeArchive("unreadable archive".into()))?;
    if &magic == b"PK" {
        extract_zip(archive, expected_name, dest, max_binary_bytes)
    } else {
        extract_tar_gz(archive, expected_name, dest, max_binary_bytes)
    }
}

fn write_binary(
    source: &mut dyn Read,
    dest: &Path,
    max_binary_bytes: u64,
) -> Result<u64, UpdateError> {
    let mut out = std::fs::OpenOptions::new();
    out.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut out, 0o755);
    let mut out = out.open(dest).map_err(UpdateError::io)?;
    let copied =
        std::io::copy(&mut source.take(max_binary_bytes + 1), &mut out).map_err(UpdateError::io)?;
    if copied > max_binary_bytes {
        return Err(UpdateError::TooLarge);
    }
    out.flush().map_err(UpdateError::io)?;
    out.sync_all().map_err(UpdateError::io)?;
    Ok(copied)
}

fn extract_tar_gz(
    archive: &Path,
    expected_name: &str,
    dest: &Path,
    max_binary_bytes: u64,
) -> Result<u64, UpdateError> {
    let file = std::fs::File::open(archive).map_err(UpdateError::io)?;
    // Bounds the decompressed stream so a gzip bomb cannot burn time or disk.
    let decoder = GzDecoder::new(file).take(max_binary_bytes + EXTRA_BUDGET);
    let mut tar = Archive::new(decoder);
    let unsafe_archive = |why: &str| UpdateError::UnsafeArchive(why.to_string());
    let mut layout = Layout::default();
    let mut written = None;
    let entries = tar
        .entries()
        .map_err(|error| UpdateError::UnsafeArchive(error.to_string()))?;
    for (index, entry) in entries.enumerate() {
        if index >= MAX_ENTRIES {
            return Err(unsafe_archive("too many entries"));
        }
        let mut entry = entry.map_err(|error| UpdateError::UnsafeArchive(error.to_string()))?;
        let is_dir = match entry.header().entry_type() {
            EntryType::Regular => false,
            EntryType::Directory => true,
            EntryType::XGlobalHeader => continue,
            _ => return Err(unsafe_archive("entry is not a regular file")),
        };
        let raw = entry
            .path()
            .map_err(|_| unsafe_archive("bad entry path"))?
            .to_string_lossy()
            .into_owned();
        match layout.classify(&raw, is_dir, expected_name)? {
            Kind::Binary => {
                if written.is_some() {
                    return Err(unsafe_archive("duplicate binary entry"));
                }
                if entry.size() > max_binary_bytes {
                    return Err(UpdateError::TooLarge);
                }
                written = Some(write_binary(&mut entry, dest, max_binary_bytes)?);
            }
            Kind::Ignored | Kind::Directory => {}
        }
    }
    written.ok_or_else(|| unsafe_archive("binary missing from archive"))
}

fn extract_zip(
    archive: &Path,
    expected_name: &str,
    dest: &Path,
    max_binary_bytes: u64,
) -> Result<u64, UpdateError> {
    let unsafe_archive = |why: String| UpdateError::UnsafeArchive(why);
    let file = std::fs::File::open(archive).map_err(UpdateError::io)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| unsafe_archive(e.to_string()))?;
    if zip.len() > MAX_ENTRIES {
        return Err(unsafe_archive("too many entries".into()));
    }
    let mut layout = Layout::default();
    let mut written = None;
    for index in 0..zip.len() {
        let mut entry = zip
            .by_index(index)
            .map_err(|e| unsafe_archive(e.to_string()))?;
        if entry.is_symlink() {
            return Err(unsafe_archive("entry is a link".into()));
        }
        // zip 9 reports an undecodable entry name as an error; such an archive is refused.
        let raw = entry
            .name()
            .map_err(|e| unsafe_archive(format!("invalid entry name: {e}")))?
            .into_owned();
        let is_dir = entry.is_dir();
        match layout.classify(&raw, is_dir, expected_name)? {
            Kind::Binary => {
                if written.is_some() {
                    return Err(unsafe_archive("duplicate binary entry".into()));
                }
                if entry.size() > max_binary_bytes {
                    return Err(UpdateError::TooLarge);
                }
                written = Some(write_binary(&mut entry, dest, max_binary_bytes)?);
            }
            Kind::Ignored | Kind::Directory => {}
        }
    }
    written.ok_or_else(|| unsafe_archive("binary missing from archive".into()))
}

#[cfg(test)]
pub(crate) mod test_archives {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/update__archive__test_archives.rs"
    ));
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/update__archive__tests.rs"
    ));
}
