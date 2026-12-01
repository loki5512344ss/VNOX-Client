
use super::{UpdateSettings};

#[test]
fn defaults_to_auto_update_and_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sub/update.json");
    assert!(UpdateSettings::load(&path).auto_update);
    UpdateSettings { auto_update: false }.save(&path).unwrap();
    assert!(!UpdateSettings::load(&path).auto_update);
    std::fs::write(&path, b"garbage").unwrap();
    assert!(UpdateSettings::load(&path).auto_update);
}
