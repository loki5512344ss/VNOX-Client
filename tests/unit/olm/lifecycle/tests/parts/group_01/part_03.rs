#[test]
fn retained_claim_recovery_survives_an_already_received_inbound_bootstrap() {
    let directory = tempfile::tempdir().unwrap();
    let identity = identity::generate("claim-receiver");
    let sender_identity = identity::generate("claim-sender");
    let own_account = "ef47d733-2f39-43ac-afd7-687491c697d3";
    let peer_account = "22222222-2222-4222-8222-222222222222";
    let path = directory.path().join("own/store");
    let mut own_store = crate::crypto::store::OlmStore::open(&path, &identity, "fixture").unwrap();
    own_store.bind_account(own_account).unwrap();
    let mut sender_store = crate::crypto::store::OlmStore::open(
        directory.path().join("sender/store"),
        &sender_identity,
        "fixture",
    )
    .unwrap();
    sender_store.bind_account(peer_account).unwrap();
    let own = crate::proto::devices::PublicDevice {
        account_id: own_account.into(),
        device_id: identity.pubkey_hex.clone(),
        bundle: Some(own_store.bundle()),
    };
    let peer = crate::proto::devices::PublicDevice {
        account_id: peer_account.into(),
        device_id: sender_identity.pubkey_hex.clone(),
        bundle: Some(sender_store.bundle()),
    };
    let claim = own_store.pending_claim(&peer).unwrap();
    sender_store
        .ensure_session(&own, own_store.generate_prekeys(1).unwrap().first())
        .unwrap();
    let request = sender_store
        .prepare(
            peer_account,
            &own,
            &uuid::Uuid::new_v4().to_string(),
            "inbound race",
            1,
        )
        .unwrap();
    let Some(crate::proto::devices::to_device_request::Body::Send(body)) = request.body else {
        panic!("send")
    };
    own_store
        .receive(
            own_account,
            &crate::proto::devices::ToDeviceEnvelope {
                delivery_id: uuid::Uuid::new_v4().to_string(),
                ordinal: "1".into(),
                sender_account_id: peer_account.into(),
                sender_device_id: peer.device_id.clone(),
                sender_key: peer.bundle.as_ref().unwrap().identity_curve25519.clone(),
                algorithm: body.algorithm,
                message_type: body.message_type,
                ciphertext: body.ciphertext,
            },
            &peer,
        )
        .unwrap();
    assert!(own_store.has_session(peer_account, &peer.device_id));
    assert_eq!(own_store.claims(), vec![claim.clone()]);
    drop(own_store);
    let mut machine = Machine::open(&path, &identity, "fixture").unwrap();
    let now = Instant::now();
    let request = registration(&machine.start(now).unwrap());
    let count = registration(
        &machine
            .device_result(registered(&request, &identity.pubkey_hex), now)
            .unwrap(),
    );
    let actions = machine
        .device_result(
            crate::proto::devices::DeviceResult {
                request_id: count.request_id,
                outcome: Some(crate::proto::devices::device_result::Outcome::Result(crate::proto::devices::DeviceReply {
                    body: Some(crate::proto::devices::device_reply::Body::PrekeyCount(
                        crate::proto::devices::DevicePrekeyCountReply { available: 32 },
                    )),
                })),
            },
            now,
        )
        .unwrap();
    let Request::Delivery(pull) = actions
        .into_iter()
        .find_map(|action| {
            if let Action::Request(request) = action {
                Some(request)
            } else {
                None
            }
        })
        .unwrap()
    else {
        panic!("pull")
    };
    let actions = machine
        .delivery_result(
            crate::proto::devices::ToDeviceResult {
                request_id: pull.request_id,
                outcome: Some(crate::proto::devices::to_device_result::Outcome::Result(
                    crate::proto::devices::ToDeviceReply {
                        body: Some(crate::proto::devices::to_device_reply::Body::Pull(crate::proto::devices::ToDevicePullReply {
                            messages: vec![],
                            has_more: false,
                        })),
                    },
                )),
            },
            now,
        )
        .unwrap();
    let directory_request = registration(&actions);
    let actions = machine
        .device_result(
            crate::proto::devices::DeviceResult {
                request_id: directory_request.request_id,
                outcome: Some(crate::proto::devices::device_result::Outcome::Result(crate::proto::devices::DeviceReply {
                    body: Some(crate::proto::devices::device_reply::Body::List(crate::proto::devices::DeviceListReply {
                        devices: vec![peer],
                    })),
                })),
            },
            now,
        )
        .unwrap();
    assert_eq!(
        registration(&actions),
        claim,
        "recovery must replay the original claim even after inbound session establishment"
    );
}
