#[test]
fn recovery_refills_claim_windows_beyond_sixty_four_without_truncation() {
    let mut fixture = Fixture::new(true);
    let mut peers = std::collections::HashMap::new();
    peers.insert(
        fixture.peer.device_id.clone(),
        (fixture.peer.clone(), fixture.prekey.clone()),
    );
    for index in 1..70 {
        let identity = identity::generate("claim-window-peer");
        let mut store = OlmStore::open(
            fixture.directory.path().join(format!("peer-{index}/store")),
            &identity,
            "fixture",
        )
        .unwrap();
        store.bind_account(PEER).unwrap();
        let peer = crate::proto::devices::PublicDevice {
            account_id: PEER.into(),
            device_id: identity.pubkey_hex,
            bundle: Some(store.bundle()),
        };
        fixture.machine.store.pending_claim(&peer).unwrap();
        peers.insert(
            peer.device_id.clone(),
            (peer, store.generate_prekeys(1).unwrap().remove(0)),
        );
    }
    let expected: std::collections::HashSet<_> = fixture
        .machine
        .store
        .claims()
        .into_iter()
        .map(|claim| claim.request_id)
        .collect();
    assert_eq!(expected.len(), 70);
    let mut actual = std::collections::HashSet::new();
    let mut actions = fixture.machine.tick(fixture.now).unwrap();
    for _ in 0..140 {
        let request = actions
            .into_iter()
            .find_map(|action| match action {
                Action::Request(Request::Device(request)) => Some(request),
                _ => None,
            })
            .expect("recovery must keep dispatching until every claim is consumed");
        let reply = match request.body.as_ref().unwrap() {
            crate::proto::devices::device_request::Body::List(_) => {
                let pending = fixture.machine.pending.as_ref().unwrap();
                let Purpose::Recover(claim) = &pending.work.purpose else {
                    panic!("recover")
                };
                let Some(crate::proto::devices::device_request::Body::ClaimPrekey(target)) = &claim.body else {
                    panic!("claim")
                };
                crate::proto::devices::device_reply::Body::List(crate::proto::devices::DeviceListReply {
                    devices: vec![peers[&target.device_id].0.clone()],
                })
            }
            crate::proto::devices::device_request::Body::ClaimPrekey(target) => {
                assert!(actual.insert(request.request_id.clone()));
                let (peer, key) = &peers[&target.device_id];
                crate::proto::devices::device_reply::Body::ClaimPrekey(crate::proto::devices::DeviceClaimPrekeyReply {
                    device: Some(peer.clone()),
                    prekey: Some(key.clone()),
                })
            }
            _ => panic!("unexpected request"),
        };
        actions = fixture
            .machine
            .device_result(
                crate::proto::devices::DeviceResult {
                    request_id: request.request_id,
                    outcome: Some(crate::proto::devices::device_result::Outcome::Result(crate::proto::devices::DeviceReply {
                        body: Some(reply),
                    })),
                },
                fixture.now,
            )
            .unwrap();
    }
    assert_eq!(actual, expected);
    assert!(fixture.machine.store.claims().is_empty());
    assert!(fixture.machine.work.is_empty());
}

#[test]
fn failed_last_device_preparation_emits_no_acceptance_or_partial_ciphertext() {
    let mut fixture = Fixture::new(false);
    fixture
        .machine
        .store
        .confirm_sent(fixture.request.id())
        .unwrap();
    let identity = identity::generate("invalid-last-device");
    let mut store = OlmStore::open(
        fixture.directory.path().join("last/store"),
        &identity,
        "fixture",
    )
    .unwrap();
    store.bind_account(PEER).unwrap();
    let peer = crate::proto::devices::PublicDevice {
        account_id: PEER.into(),
        device_id: identity.pubkey_hex,
        bundle: Some(store.bundle()),
    };
    let logical = uuid::Uuid::new_v4().to_string();
    let actions = fixture
        .machine
        .send(PEER, &logical, "keep this unaccepted draft", 2, fixture.now)
        .unwrap();
    let directory = actions
        .into_iter()
        .find_map(|action| match action {
            Action::Request(Request::Device(request)) => Some(request),
            _ => None,
        })
        .unwrap();
    let actions = fixture
        .machine
        .device_result(
            crate::proto::devices::DeviceResult {
                request_id: directory.request_id,
                outcome: Some(crate::proto::devices::device_result::Outcome::Result(crate::proto::devices::DeviceReply {
                    body: Some(crate::proto::devices::device_reply::Body::List(crate::proto::devices::DeviceListReply {
                        devices: vec![fixture.peer.clone(), peer.clone()],
                    })),
                })),
            },
            fixture.now,
        )
        .unwrap();
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, Action::Message(_)))
    );
    let claim = actions
        .into_iter()
        .find_map(|action| match action {
            Action::Request(Request::Device(request)) => Some(request),
            _ => None,
        })
        .unwrap();
    assert!(
        fixture
            .machine
            .device_result(
                crate::proto::devices::DeviceResult {
                    request_id: claim.request_id,
                    outcome: Some(crate::proto::devices::device_result::Outcome::Result(crate::proto::devices::DeviceReply {
                        body: Some(crate::proto::devices::device_reply::Body::ClaimPrekey(
                            crate::proto::devices::DeviceClaimPrekeyReply {
                                device: Some(peer),
                                prekey: Some(crate::proto::devices::PublicPrekey {
                                    key_id: "1".into(),
                                    key: vec![]
                                }),
                            }
                        )),
                    })),
                },
                fixture.now
            )
            .is_err()
    );
    assert!(fixture.machine.store.pending().is_empty());
    assert!(
        fixture
            .machine
            .store
            .history()
            .iter()
            .all(|message| message.message_id != logical)
    );
}
