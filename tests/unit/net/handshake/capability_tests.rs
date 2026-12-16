use crate::proto::v5::{
    self, Capability, Session,
    codes::{capability_numbers, error_code_or_internal, negotiate},
};
use crate::proto::wire;
use prost::Message;

#[test]
fn v5_session_capabilities_roundtrip_and_negotiation_drops_unknown() {
    let session = Session {
        session_id: "s".into(),
        token: "t".into(),
        expires_at: 0,
        node_admin: false,
        capabilities: capability_numbers(&[
            Capability::LiveProfiles,
            Capability::Forums,
            Capability::DeviceDelivery,
        ]),
    };
    let encoded = session.encode_to_vec();
    let decoded = Session::decode(encoded.as_slice()).unwrap();
    assert_eq!(decoded, session);
    assert_eq!(
        negotiate(&session.capabilities, &[Capability::Forums as i32, 4242]),
        vec![Capability::Forums]
    );
    assert_eq!(error_code_or_internal(9999), v5::ErrorCode::Internal);
}

#[test]
fn legacy_desktop_features_remain_wire_compatible() {
    let legacy: wire::Session = wire::decode(&[10, 1, b's', 18, 1, b't']).unwrap();
    assert!(!legacy.node_admin);
    assert!(!legacy.live_profiles);
    assert!(!legacy.lnex_phase1);
    let mut privileged = legacy;
    privileged.node_admin = true;
    privileged.live_profiles = true;
    let bytes = wire::encode(&privileged).unwrap();
    assert!(wire::decode::<wire::Session>(&bytes).unwrap().node_admin);
    assert!(wire::decode::<wire::Session>(&bytes).unwrap().live_profiles);
}
