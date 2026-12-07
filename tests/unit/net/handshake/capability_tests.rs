use crate::proto::{payloads::SessionPayload, wire};

#[test]
fn legacy_sessions_do_not_advertise_admin_and_new_flag_roundtrips() {
    let legacy: SessionPayload = wire::decode(&[10, 1, b's', 18, 1, b't']).unwrap();
    assert!(!legacy.node_admin);
    assert!(!legacy.live_profiles);
    assert!(!legacy.lnex_phase1);
    let mut privileged = legacy;
    privileged.node_admin = true;
    privileged.live_profiles = true;
    let bytes = wire::encode(&privileged).unwrap();
    assert!(wire::decode::<SessionPayload>(&bytes).unwrap().node_admin);
    assert!(
        wire::decode::<SessionPayload>(&bytes)
            .unwrap()
            .live_profiles
    );
}
