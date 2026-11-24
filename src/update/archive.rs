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

use super::UpdateError;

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
    use flate2::Compression;
    use flate2::write::GzEncoder;

    /// One entry of a hand-built test archive.
    pub struct Entry<'a> {
        pub name: &'a str,
        pub kind: u8,
        pub data: &'a [u8],
        pub link: &'a str,
    }

    /// Builds a tar.gz writing the raw header name, so names tar refuses to create (`..`,
    /// absolute) can be tested.
    pub fn build(entries: &[Entry]) -> Vec<u8> {
        let mut tar = Vec::new();
        for entry in entries {
            let mut header = tar::Header::new_ustar();
            let name = entry.name.as_bytes();
            header.as_old_mut().name[..name.len()].copy_from_slice(name);
            let link = entry.link.as_bytes();
            header.as_old_mut().linkname[..link.len()].copy_from_slice(link);
            header.set_size(entry.data.len() as u64);
            header.set_mode(0o755);
            header.set_entry_type(tar::EntryType::new(entry.kind));
            header.set_cksum();
            tar.extend_from_slice(header.as_bytes());
            tar.extend_from_slice(entry.data);
            let pad = (512 - entry.data.len() % 512) % 512;
            tar.extend(std::iter::repeat_n(0u8, pad));
        }
        tar.extend(std::iter::repeat_n(0u8, 1024));
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        std::io::Write::write_all(&mut gz, &tar).unwrap();
        gz.finish().unwrap()
    }

    pub fn single(name: &str, data: &[u8]) -> Vec<u8> {
        build(&[Entry {
            name,
            kind: b'0',
            data,
            link: "",
        }])
    }
}

#[cfg(test)]
mod tests {
    use super::test_archives::*;
    use super::*;

    fn run(bytes: &[u8], limit: u64) -> (tempfile::TempDir, Result<u64, UpdateError>) {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("a.tar.gz");
        std::fs::write(&archive, bytes).unwrap();
        let result = extract_binary(&archive, "vnox-client", &dir.path().join("out"), limit);
        (dir, result)
    }

    #[test]
    fn extracts_the_expected_binary() {
        let (dir, result) = run(&single("vnox-client", b"BIN"), 100);
        assert_eq!(result.unwrap(), 3);
        assert_eq!(std::fs::read(dir.path().join("out")).unwrap(), b"BIN");
    }

    #[test]
    fn accepts_dot_slash_prefix() {
        assert!(run(&single("./vnox-client", b"BIN"), 100).1.is_ok());
    }

    #[test]
    fn rejects_path_traversal() {
        for name in [
            "../vnox-client",
            "../../etc/passwd",
            "/etc/passwd",
            "a/../vnox-client",
        ] {
            let (dir, result) = run(&single(name, b"x"), 100);
            assert!(
                matches!(result, Err(UpdateError::UnsafeArchive(_))),
                "{name}"
            );
            assert!(!dir.path().join("out").exists());
        }
    }

    #[test]
    fn rejects_nested_and_extra_entries() {
        assert!(run(&single("a/b/vnox-client", b"x"), 100).1.is_err());
        assert!(run(&single("dir/other", b"x"), 100).1.is_err());
        let two = build(&[
            Entry {
                name: "vnox-client",
                kind: b'0',
                data: b"x",
                link: "",
            },
            Entry {
                name: "other",
                kind: b'0',
                data: b"x",
                link: "",
            },
        ]);
        assert!(run(&two, 100).1.is_err());
        let dup = build(&[
            Entry {
                name: "vnox-client",
                kind: b'0',
                data: b"x",
                link: "",
            },
            Entry {
                name: "vnox-client",
                kind: b'0',
                data: b"y",
                link: "",
            },
        ]);
        assert!(run(&dup, 100).1.is_err());
    }

    #[test]
    fn rejects_symlink_and_hardlink_entries() {
        for kind in *b"21" {
            let bytes = build(&[Entry {
                name: "vnox-client",
                kind,
                data: b"",
                link: "/etc/passwd",
            }]);
            let (dir, result) = run(&bytes, 100);
            assert!(matches!(result, Err(UpdateError::UnsafeArchive(_))));
            assert!(!dir.path().join("out").exists());
        }
    }

    #[test]
    fn rejects_directory_entry() {
        let bytes = build(&[Entry {
            name: "vnox-client",
            kind: b'5',
            data: b"",
            link: "",
        }]);
        assert!(run(&bytes, 100).1.is_err());
    }

    #[test]
    fn rejects_oversized_binary() {
        let (_dir, result) = run(&single("vnox-client", &[0u8; 500]), 100);
        assert!(matches!(result, Err(UpdateError::TooLarge)));
    }

    #[test]
    fn rejects_missing_binary_and_garbage() {
        assert!(run(&build(&[]), 100).1.is_err());
        assert!(run(b"not gzip", 100).1.is_err());
    }

    fn file<'a>(name: &'a str, data: &'a [u8]) -> Entry<'a> {
        Entry {
            name,
            kind: b'0',
            data,
            link: "",
        }
    }

    #[test]
    fn accepts_the_release_ci_layout() {
        let bytes = build(&[
            Entry {
                name: "vnox-client-0.2.0-linux-x86_64/",
                kind: b'5',
                data: b"",
                link: "",
            },
            file("vnox-client-0.2.0-linux-x86_64/vnox-client", b"BIN"),
            file("vnox-client-0.2.0-linux-x86_64/LICENSE", b"lic"),
            file("vnox-client-0.2.0-linux-x86_64/README.md", b"readme"),
        ]);
        let (dir, result) = run(&bytes, 100);
        assert_eq!(result.unwrap(), 3);
        assert_eq!(std::fs::read(dir.path().join("out")).unwrap(), b"BIN");
        // Only the binary is written.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn rejects_mixed_or_multiple_wrappers() {
        let two = build(&[file("a/vnox-client", b"x"), file("b/LICENSE", b"x")]);
        assert!(run(&two, 100).1.is_err());
        let mixed = build(&[file("LICENSE", b"x"), file("a/vnox-client", b"x")]);
        assert!(run(&mixed, 100).1.is_err());
    }

    fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write;
        let mut out = std::io::Cursor::new(Vec::new());
        let mut zip = zip::ZipWriter::new(&mut out);
        for (name, data) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
        out.into_inner()
    }

    #[test]
    fn extracts_from_a_zip_and_rejects_bad_zips() {
        let good = zip_bytes(&[("w/vnox-client", b"EXE"), ("w/LICENSE", b"l")]);
        let (dir, result) = run(&good, 100);
        assert_eq!(result.unwrap(), 3);
        assert_eq!(std::fs::read(dir.path().join("out")).unwrap(), b"EXE");
        for name in [
            "../vnox-client",
            "/abs/vnox-client",
            "w\\..\\vnox-client",
            "w/x/vnox-client",
        ] {
            let bad = zip_bytes(&[(name, b"x")]);
            assert!(
                matches!(run(&bad, 100).1, Err(UpdateError::UnsafeArchive(_))),
                "{name}"
            );
        }
        assert!(matches!(
            run(&zip_bytes(&[("vnox-client", &[0u8; 500])]), 100).1,
            Err(UpdateError::TooLarge)
        ));
    }
}
