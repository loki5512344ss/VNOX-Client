#[test]
fn fanout_acceptance_waits_for_every_claim_and_all_ciphertexts_survive_crash() {
    let directory = tempfile::tempdir().unwrap();
    let identity = identity::generate("fanout");
    let peer_account = "22222222-2222-4222-8222-222222222222";
    let path = directory.path().join("own/store");
    let mut peers = Vec::new();
    let mut keys = Vec::new();
    for index in 0..2 {
        let identity = identity::generate("fanout-recipient");
        let mut store = crate::crypto::store::OlmStore::open(
            directory.path().join(format!("peer{index}/store")),
            &identity,
            "fixture",
        )
        .unwrap();
        store.bind_account(peer_account).unwrap();
        peers.push(crate::proto::devices::PublicDevice {
            account_id: peer_account.into(),
            device_id: identity.pubkey_hex,
            bundle: Some(store.bundle()),
        });
        keys.push(store.generate_prekeys(1).unwrap().remove(0));
    }
    let mut machine = Machine::open(&path, &identity, "fixture").unwrap();
    let now = Instant::now();
    let register = registration(&machine.start(now).unwrap());
    let count = registration(
        &machine
            .device_result(registered(&register, &identity.pubkey_hex), now)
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
    let logical = uuid::Uuid::new_v4().to_string();
    assert!(
        machine
            .send(peer_account, &logical, "atomic fanout draft", 1, now)
            .unwrap()
            .is_empty()
    );
    let directory_request = registration(
        &machine
            .delivery_result(
                crate::proto::devices::ToDeviceResult {
                    request_id: pull.request_id,
                    outcome: Some(crate::proto::devices::to_device_result::Outcome::Result(
                        crate::proto::devices::ToDeviceReply {
                            body: Some(crate::proto::devices::to_device_reply::Body::Pull(
                                crate::proto::devices::ToDevicePullReply {
                                    messages: vec![],
                                    has_more: false,
                                },
                            )),
                        },
                    )),
                },
                now,
            )
            .unwrap(),
    );
    let mut actions = machine
        .device_result(
            crate::proto::devices::DeviceResult {
                request_id: directory_request.request_id,
                outcome: Some(crate::proto::devices::device_result::Outcome::Result(crate::proto::devices::DeviceReply {
                    body: Some(crate::proto::devices::device_reply::Body::List(crate::proto::devices::DeviceListReply {
                        devices: peers.clone(),
                    })),
                })),
            },
            now,
        )
        .unwrap();
    for (peer, prekey) in peers.iter().zip(keys) {
        assert!(
            !actions
                .iter()
                .any(|action| matches!(action, Action::Message(_))),
            "draft cannot be accepted while any selected session is missing"
        );
        let claim = registration(&actions);
        actions = machine
            .device_result(
                crate::proto::devices::DeviceResult {
                    request_id: claim.request_id,
                    outcome: Some(crate::proto::devices::device_result::Outcome::Result(crate::proto::devices::DeviceReply {
                        body: Some(crate::proto::devices::device_reply::Body::ClaimPrekey(
                            crate::proto::devices::DeviceClaimPrekeyReply {
                                device: Some(peer.clone()),
                                prekey: Some(prekey),
                            },
                        )),
                    })),
                },
                now,
            )
            .unwrap();
    }
    assert_eq!(
        actions
            .iter()
            .filter(
                |action| matches!(action,Action::Message(message) if message.message_id == logical)
            )
            .count(),
        1
    );
    drop(machine); // Crash before the first send receipt or second device transport.
    let store = crate::crypto::store::OlmStore::open(&path, &identity, "fixture").unwrap();
    let pending = store.pending();
    assert_eq!(
        pending.len(),
        2,
        "acceptance requires both exact ciphertexts durably queued"
    );
    assert_ne!(pending[0].request_id, pending[1].request_id);
    let targets: std::collections::HashSet<_> = pending
        .iter()
        .map(|request| {
            let Some(crate::proto::devices::to_device_request::Body::Send(body)) = &request.body else {
                panic!("send")
            };
            body.recipient_device_id.clone()
        })
        .collect();
    assert_eq!(
        targets,
        peers.into_iter().map(|peer| peer.device_id).collect()
    );
    assert_eq!(
        store
            .history()
            .iter()
            .filter(|message| message.message_id == logical)
            .count(),
        1
    );
}
