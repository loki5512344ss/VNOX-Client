use super::{
    TrustKind, TrustStore, display_fingerprint, normalize_fingerprint, parse_address,
    spki_fingerprint,
};
use crate::util::encoding::hex;
use sha2::{Digest, Sha256};
use std::path::PathBuf;

fn temp_path() -> PathBuf {
    std::env::temp_dir()
        .join(format!("vnox-trust-{}", uuid::Uuid::new_v4()))
        .join("known_servers.json")
}

#[test]
fn address_forms_are_normalised() {
    assert_eq!(
        parse_address("Example.ORG").unwrap().key,
        "example.org:7600"
    );
    assert_eq!(
        parse_address("lnexs://example.org:7700").unwrap().key,
        "example.org:7700"
    );
    assert_eq!(parse_address("lnex://[::1]").unwrap().key, "[::1]:7600");
    assert_eq!(parse_address("127.0.0.1:1").unwrap().port, 1);
    for bad in ["", "host/path", "user@host", "host?x", "host#x", "a b"] {
        assert!(parse_address(bad).is_err(), "{bad}");
    }
}

#[test]
fn fingerprint_normalisation_and_display() {
    let hex64 = "ab".repeat(32);
    let colons = hex64
        .as_bytes()
        .chunks(2)
        .map(|c| String::from_utf8_lossy(c).to_string())
        .collect::<Vec<_>>()
        .join(":")
        .to_ascii_uppercase();
    assert_eq!(normalize_fingerprint(&colons).unwrap(), hex64);
    assert_eq!(
        normalize_fingerprint(&format!("sha256:{hex64}")).unwrap(),
        hex64
    );
    assert!(normalize_fingerprint("abcd").is_err());
    assert!(normalize_fingerprint(&"zz".repeat(32)).is_err());
    assert_eq!(display_fingerprint(&hex64), colons);
}

#[test]
fn spki_fingerprint_of_ed25519_certificate_is_hash_of_fixed_prefix_and_key() {
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ED25519).unwrap();
    let cert = rcgen::CertificateParams::new(vec!["x.example".into()])
        .unwrap()
        .self_signed(&key)
        .unwrap();
    let mut spki = vec![
        0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
    ];
    spki.extend_from_slice(key.public_key_raw());
    assert_eq!(
        spki_fingerprint(cert.der().as_ref()).unwrap(),
        hex::encode(&Sha256::digest(&spki))
    );
    assert!(spki_fingerprint(b"junk").is_err());
}

#[test]
fn records_persist_with_private_permissions_and_forget_works() {
    let path = temp_path();
    let store = TrustStore::load(path.clone());
    let fingerprint = "cd".repeat(32);
    store.pin("h:7600", &fingerprint).unwrap();
    store.set_identity("h:7600", &"11".repeat(32)).unwrap();
    // The identity of a known server can never be silently replaced.
    assert!(store.set_identity("h:7600", &"22".repeat(32)).is_err());
    let reloaded = TrustStore::load(path.clone());
    let record = reloaded.get("h:7600").unwrap();
    assert_eq!(record.trust, TrustKind::Pin);
    assert_eq!(record.spki_sha256.as_deref(), Some(fingerprint.as_str()));
    assert_eq!(record.identity.as_deref(), Some("11".repeat(32).as_str()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    reloaded.forget("h:7600").unwrap();
    assert!(TrustStore::load(path.clone()).get("h:7600").is_none());
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn corrupt_store_starts_empty_instead_of_trusting() {
    let path = temp_path();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"{not json").unwrap();
    let store = TrustStore::load(path.clone());
    assert!(store.get("h:7600").is_none());
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn public_ca_record_is_not_overwritten_and_pin_rejects_bad_hex() {
    let store = TrustStore::in_memory();
    store.trust_public_ca("h:1").unwrap();
    store.trust_public_ca("h:1").unwrap();
    assert_eq!(store.get("h:1").unwrap().trust, TrustKind::Ca);
    assert!(store.pin("h:1", "nothex").is_err());
}
