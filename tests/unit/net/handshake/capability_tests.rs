use crate::proto::v5::{
    self, Capability, Session,
    codes::{capability_numbers, error_code_or_internal, negotiate},
};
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
fn session_defaults_and_capabilities_roundtrip() {
    let default = Session::decode(&[][..]).unwrap();
    assert!(!default.node_admin);
    assert!(default.capabilities.is_empty());
    let privileged = Session {
        session_id: "s".into(),
        token: "t".into(),
        node_admin: true,
        capabilities: capability_numbers(&[Capability::LiveProfiles, Capability::Forums]),
        ..Default::default()
    };
    let bytes = privileged.encode_to_vec();
    let decoded = Session::decode(bytes.as_slice()).unwrap();
    assert!(decoded.node_admin);
    assert_eq!(decoded.capabilities, privileged.capabilities);
}
