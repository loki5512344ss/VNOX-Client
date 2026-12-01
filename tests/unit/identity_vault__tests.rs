
use super::{VAULT_SCHEME, Vault};

// Interoperability fixture generated independently with argon2-cffi and
// cryptography; protects the persisted v1 format across dependency upgrades.
#[test]
fn opens_existing_v1_argon2id_chacha20poly1305_vault() {
    let vault = Vault {
        version: 1,
        scheme: VAULT_SCHEME.into(),
        salt: "000102030405060708090a0b0c0d0e0f".into(),
        nonce: "000102030405060708090a0b".into(),
        ciphertext: "cc2ab47332e00693eb755fd8b8e1e7751b60ef91ce79c195ffbe9c82157243e45689e4e788"
            .into(),
        plaintext: None,
    };
    assert_eq!(
        vault.open(Some("correct horse battery staple")).unwrap(),
        r#"{"nickname":"legacy"}"#,
    );
}

#[test]
fn invalid_nonce_returns_error_instead_of_panicking() {
    let mut vault = Vault::seal("secret", Some("passphrase")).unwrap();
    vault.nonce = "00".into();
    assert!(vault.open(Some("passphrase")).is_err());
}

#[test]
fn roundtrip_encrypted() {
    let inner = r#"{"nickname":"alice","pubkey_hex":"abcd","privkey_hex":"0011"}"#;
    let v = Vault::seal(inner, Some("hunter2")).unwrap();
    assert!(v.is_encrypted());
    let opened = v.open(Some("hunter2")).unwrap();
    assert_eq!(opened, inner);
}

#[test]
fn wrong_passphrase_fails() {
    let v = Vault::seal("secret", Some("hunter2")).unwrap();
    assert!(v.open(Some("wrong")).is_err());
}

#[test]
fn plaintext_roundtrip() {
    let inner = r#"{"nickname":"bob"}"#;
    let v = Vault::seal(inner, None).unwrap();
    assert!(!v.is_encrypted());
    let opened = v.open(None).unwrap();
    assert_eq!(opened, inner);
}

#[test]
fn empty_passphrase_treated_as_plain() {
    let v = Vault::seal("x", Some("")).unwrap();
    assert!(!v.is_encrypted());
}
