use super::{UpdateError, extract_binary};

use super::test_archives::*;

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
