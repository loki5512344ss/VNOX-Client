use super::{
    AccountSummary, Identity, Value, json, now, validate_proof,
};
use super::storage::{StoredAccount, load_at, queue_revocation, save_at, update_summary_at};
use crate::util::encoding::hex;

fn response(identity: &Identity, issued: i64, expires: i64) -> Value {
    let claim = json!({"version":1,"issuer":uuid::Uuid::new_v4().to_string(),"subject":uuid::Uuid::new_v4().to_string(),"public_key":identity.pubkey_hex,"audience":"vnox-gateway","issued_at":issued,"expires_at":expires});
    json!({"account_proof":{"claims":hex::encode(&serde_json::to_vec(&claim).unwrap()),"signature":"00".repeat(64)}})
}
#[test]
fn refreshed_website_avatar_is_persisted_and_stale_enrollment_cannot_restore_it() {
    let identity = crate::crypto::identity::generate("profile");
    let directory =
        std::env::temp_dir().join(format!("vnox-profile-test-{}", uuid::Uuid::new_v4()));
    let path = directory.join("central.json");
    let original = StoredAccount {
        version: 1,
        public_key: identity.pubkey_hex.clone(),
        refresh_secret: "01".repeat(32),
        user: AccountSummary {
            user_id: uuid::Uuid::new_v4().to_string(),
            handle: "profile".into(),
            display_name: "Old Name".into(),
            avatar_url: Some("/v1/avatars/old".into()),
            profile_complete: false,
        },
    };
    save_at(&path, &original).unwrap();
    let mut fresh = original.user.clone();
    fresh.avatar_url = Some("/v1/avatars/new".into());
    fresh.display_name = "New Name".into();
    update_summary_at(&path, &identity, &original, fresh.clone()).unwrap();
    assert_eq!(load_at(&path, &identity).unwrap().unwrap().user, fresh);
    let mut replacement = original;
    replacement.refresh_secret = "02".repeat(32);
    save_at(&path, &replacement).unwrap();
    let mut old_request = replacement.user.clone();
    old_request.avatar_url = Some("/v1/avatars/stale".into());
    let mut stale = StoredAccount {
        version: 1,
        public_key: identity.pubkey_hex.clone(),
        refresh_secret: "01".repeat(32),
        user: replacement.user.clone(),
    };
    assert!(update_summary_at(&path, &identity, &stale, old_request.clone()).is_err());
    assert_eq!(
        load_at(&path, &identity).unwrap().unwrap().user,
        replacement.user
    );
    stale.refresh_secret = replacement.refresh_secret;
    std::fs::remove_file(&path).unwrap();
    assert!(update_summary_at(&path, &identity, &stale, old_request).is_err());
    assert!(
        !path.exists(),
        "sign-out must not be undone by late refresh"
    );
    std::fs::remove_dir(directory).unwrap();
}
#[test]
fn queued_revocation_atomically_disables_admission_and_preserves_retry_secret() {
    let directory = std::env::temp_dir().join(format!("vnox-revoke-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&directory).unwrap();
    let active = directory.join("central.json");
    std::fs::write(&active, b"retry secret").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&active, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let tombstone = queue_revocation(&active).unwrap();
    assert!(!active.exists());
    assert_eq!(std::fs::read(&tombstone).unwrap(), b"retry secret");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&tombstone).unwrap().permissions().mode() & 0o077,
            0
        );
    }
    std::fs::remove_file(tombstone).unwrap();
    std::fs::remove_dir(directory).unwrap();
}
#[test]
fn rejects_other_identity_expiry_and_overlong_proof() {
    let identity = crate::crypto::identity::generate("test");
    let t = now();
    assert!(validate_proof(&response(&identity, t, t + 600), &identity).is_ok());
    assert!(
        validate_proof(
            &response(&identity, t, t + 600),
            &crate::crypto::identity::generate("other")
        )
        .is_err()
    );
    assert!(validate_proof(&response(&identity, t - 601, t - 1), &identity).is_err());
    assert!(validate_proof(&response(&identity, t, t + 601), &identity).is_err());
    assert!(validate_proof(&response(&identity, t + 60, t + 600), &identity).is_err());
}
