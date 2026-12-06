use super::{Activation, BINARY_NAME, Layout, Path, PathBuf, UpdateError};

use crate::update::download::archive::test_archives::single;

fn fixture(mode: Activation) -> (tempfile::TempDir, Layout) {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout {
        releases_dir: dir.path().join("lib/releases"),
        launcher: dir.path().join("bin/vnox-client"),
        downloads_dir: dir.path().join("dl"),
        activation: mode,
    };
    (dir, layout)
}

fn archive(dir: &Path, name: &str, body: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, single(BINARY_NAME, body)).unwrap();
    path
}

#[cfg(unix)]
#[test]
fn install_swaps_link_and_keeps_previous_then_rolls_back() {
    let (dir, layout) = fixture(Activation::SwapLink);
    let a1 = archive(dir.path(), "1.tgz", b"v1");
    let a2 = archive(dir.path(), "2.tgz", b"v2");
    layout.install_archive("0.1.0", &a1, 1000).unwrap();
    assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"v1");
    layout.install_archive("0.2.0", &a2, 1000).unwrap();
    assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"v2");
    let state = layout.state();
    assert!(
        state
            .previous
            .as_ref()
            .unwrap()
            .starts_with(layout.releases_dir.join("0.1.0"))
    );

    layout.rollback().unwrap();
    assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"v1");
    // Rolling back again returns to the newer release.
    layout.rollback().unwrap();
    assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"v2");
}

#[cfg(unix)]
#[test]
fn old_releases_are_pruned_but_current_and_previous_stay() {
    let (dir, layout) = fixture(Activation::SwapLink);
    for (i, v) in ["0.1.0", "0.2.0", "0.3.0"].iter().enumerate() {
        let a = archive(dir.path(), &format!("{i}.tgz"), v.as_bytes());
        layout.install_archive(v, &a, 1000).unwrap();
    }
    assert!(!layout.releases_dir.join("0.1.0").exists());
    assert!(layout.releases_dir.join("0.2.0").exists());
    assert!(layout.releases_dir.join("0.3.0").exists());
}

#[cfg(unix)]
#[test]
fn plain_file_launcher_is_preserved_for_rollback() {
    let (dir, layout) = fixture(Activation::SwapLink);
    std::fs::create_dir_all(layout.launcher.parent().unwrap()).unwrap();
    std::fs::write(&layout.launcher, b"legacy").unwrap();
    let a = archive(dir.path(), "1.tgz", b"new");
    layout.install_archive("0.2.0", &a, 1000).unwrap();
    assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"new");
    layout.rollback().unwrap();
    assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"legacy");
}

#[cfg(unix)]
#[test]
fn failed_extraction_leaves_the_active_release_untouched() {
    let (dir, layout) = fixture(Activation::SwapLink);
    let a1 = archive(dir.path(), "1.tgz", b"v1");
    layout.install_archive("0.1.0", &a1, 1000).unwrap();
    let bad = dir.path().join("bad.tgz");
    std::fs::write(&bad, single("../evil", b"x")).unwrap();
    assert!(layout.install_archive("0.2.0", &bad, 1000).is_err());
    assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"v1");
    assert!(!layout.releases_dir.join("0.2.0").exists());
    let leftovers: Vec<_> = std::fs::read_dir(&layout.releases_dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(".staging"))
        .collect();
    assert!(leftovers.is_empty());
}

#[test]
fn rollback_without_previous_is_an_error() {
    let (_dir, layout) = fixture(Activation::SwapLink);
    assert!(matches!(
        layout.rollback(),
        Err(UpdateError::NoPreviousRelease)
    ));
}

#[test]
fn version_must_not_be_a_path() {
    let (dir, layout) = fixture(Activation::SwapLink);
    let a = archive(dir.path(), "1.tgz", b"x");
    assert!(layout.install_archive("../../x", &a, 1000).is_err());
}

#[test]
fn windows_style_install_stages_then_swaps_on_start() {
    let (dir, layout) = fixture(Activation::StageForRestart);
    std::fs::create_dir_all(layout.launcher.parent().unwrap()).unwrap();
    std::fs::write(&layout.launcher, b"old").unwrap();
    let a = archive(dir.path(), "1.tgz", b"new");
    layout.install_archive("0.2.0", &a, 1000).unwrap();
    // Nothing replaced yet: the running executable stays as it is.
    assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"old");
    assert!(layout.state().pending.is_some());

    assert!(layout.apply_pending().unwrap());
    assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"new");
    let state = layout.state();
    assert!(state.pending.is_none());
    assert_eq!(std::fs::read(state.previous.unwrap()).unwrap(), b"old");
    assert!(!layout.apply_pending().unwrap());
}

#[test]
fn windows_style_rollback_stages_previous() {
    let (dir, layout) = fixture(Activation::StageForRestart);
    std::fs::create_dir_all(layout.launcher.parent().unwrap()).unwrap();
    std::fs::write(&layout.launcher, b"old").unwrap();
    let a = archive(dir.path(), "1.tgz", b"new");
    layout.install_archive("0.2.0", &a, 1000).unwrap();
    layout.apply_pending().unwrap();
    layout.rollback().unwrap();
    assert!(layout.apply_pending().unwrap());
    assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"old");
}
