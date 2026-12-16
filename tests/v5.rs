#[path = "v5/errors.rs"]
mod errors;
#[path = "v5/frame.rs"]
mod frame;
#[path = "v5/handshake.rs"]
mod handshake;
#[path = "v5/requests.rs"]
mod requests;

use vnox_client::proto::v5::{
    Capability,
    transcript::{ClientAuthFields, ServerHelloFields, client_transcript, server_transcript},
};

fn lp(bytes: &[u8]) -> Vec<u8> {
    let mut out = (bytes.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(bytes);
    out
}

fn u32be(value: u32) -> Vec<u8> {
    value.to_be_bytes().to_vec()
}

const BINDING: [u8; 4] = [1, 2, 3, 4];
const SERVER_KEY: [u8; 3] = [9, 9, 9];
const CHALLENGE: [u8; 2] = [7, 8];

#[test]
fn transcript_layout_matches_reference_bytes() {
    assert_eq!(
        vnox_client::proto::v5::transcript::EXPORTER_LABEL,
        b"EXPORTER-VNOX-LNEx-v5-channel-binding"
    );
    assert_eq!(
        vnox_client::net::transport::EXPORTER_LABEL,
        b"EXPORTER-VNOX-LNEx-v5-channel-binding"
    );
    let caps = [Capability::Forums, Capability::LiveProfiles];
    let server_fields = ServerHelloFields {
        protocol_min: 5,
        protocol_max: 6,
        capabilities: &caps,
        node_name: "Узел",
        private_mode: true,
        server_pubkey: &SERVER_KEY,
        challenge: &CHALLENGE,
    };
    let mut expected_server = b"VNOX-LNEx-v5-server-hello\0".to_vec();
    expected_server.extend(lp(&BINDING));
    expected_server.extend(u32be(5));
    expected_server.extend(u32be(6));
    expected_server.extend(u32be(2));
    expected_server.extend(u32be(1));
    expected_server.extend(u32be(4));
    expected_server.extend(lp("Узел".as_bytes()));
    expected_server.push(1);
    expected_server.extend(lp(&SERVER_KEY));
    expected_server.extend(lp(&CHALLENGE));
    assert_eq!(server_transcript(&BINDING, &server_fields), expected_server);
    assert_eq!(
        server_transcript(&BINDING, &server_fields),
        server_transcript(
            &BINDING,
            &ServerHelloFields {
                capabilities: &[Capability::LiveProfiles, Capability::Forums],
                ..server_fields
            }
        )
    );
    assert_ne!(
        server_transcript(&BINDING, &server_fields),
        server_transcript(&[4, 3, 2, 1], &server_fields)
    );

    let server_signature = [3u8; 4];
    let client_caps = [Capability::LivekitVoice, Capability::Forums];
    let auth_fields = ClientAuthFields {
        protocol_version: 5,
        capabilities: &client_caps,
        client_pubkey: &[5, 5],
        nickname: "ник",
        account_proof: &[6, 6, 6],
    };
    let mut expected_client = b"VNOX-LNEx-v5-client-auth\0".to_vec();
    expected_client.extend(lp(&BINDING));
    expected_client.extend(lp(&SERVER_KEY));
    expected_client.extend(lp(&CHALLENGE));
    expected_client.extend(lp(&server_signature));
    expected_client.extend(u32be(5));
    expected_client.extend(u32be(2));
    expected_client.extend(u32be(4));
    expected_client.extend(u32be(6));
    expected_client.extend(lp(&[5, 5]));
    expected_client.extend(lp("ник".as_bytes()));
    expected_client.extend(lp(&[6, 6, 6]));
    assert_eq!(
        client_transcript(
            &BINDING,
            &SERVER_KEY,
            &CHALLENGE,
            &server_signature,
            &auth_fields,
        ),
        expected_client
    );
}
