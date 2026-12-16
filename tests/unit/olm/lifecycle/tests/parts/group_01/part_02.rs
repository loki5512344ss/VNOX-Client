#[test]
fn publish_application_error_abandons_the_non_idempotent_attempt() {
    let (_directory, mut machine, device_id) = fixture();
    let now = Instant::now();
    let original = publishing(&mut machine, &device_id, now);
    machine
        .device_result(
            crate::proto::devices::DeviceResult {
                request_id: original.request_id.clone(),
                outcome: Some(crate::proto::devices::device_result::Outcome::Error(crate::proto::v5::Error {
                    code: crate::proto::v5::ErrorCode::Internal as i32,
                    message: "storage unavailable".into(),
                    ..Default::default()
                })),
            },
            now,
        )
        .unwrap();
    for action in machine.tick(now + Duration::from_secs(15)).unwrap() {
        if let Action::Request(Request::Device(request)) = action {
            assert_ne!(request.request_id, original.request_id);
            assert!(!matches!(
                request.body,
                Some(crate::proto::devices::device_request::Body::PublishPrekeys(_))
            ));
        }
    }
}

#[test]
fn fatal_gateway_error_explicitly_revokes_olm_readiness() {
    let (_directory, mut machine, device_id) = fixture();
    let now = Instant::now();
    let request = registration(&machine.start(now).unwrap());
    let count = registration(
        &machine
            .device_result(registered(&request, &device_id), now)
            .unwrap(),
    );
    let actions = machine
        .device_result(
            crate::proto::devices::DeviceResult {
                request_id: count.request_id,
                outcome: Some(crate::proto::devices::device_result::Outcome::Error(crate::proto::v5::Error {
                    code: crate::proto::v5::ErrorCode::CapabilityRequired as i32,
                    message: "unsupported".into(),
                    ..Default::default()
                })),
            },
            now,
        )
        .unwrap();
    assert!(
        actions
            .iter()
            .any(|action| matches!(action, Action::Unavailable))
    );
    assert!(!machine.is_ready());
}

#[test]
fn restart_drains_a_second_bounded_window_of_durable_sends() {
    let directory = tempfile::tempdir().unwrap();
    let identity = identity::generate("recovery");
    let other = identity::generate("recipient");
    let account = "ef47d733-2f39-43ac-afd7-687491c697d3";
    let peer_account = "22222222-2222-4222-8222-222222222222";
    let mut store = crate::crypto::store::OlmStore::open(
        directory.path().join("olm.json"),
        &identity,
        "fixture",
    )
    .unwrap();
    store.bind_account(account).unwrap();
    let mut recipient = crate::crypto::store::OlmStore::open(
        directory.path().join("recipient/olm.json"),
        &other,
        "fixture",
    )
    .unwrap();
    recipient.bind_account(peer_account).unwrap();
    let peer = crate::proto::devices::PublicDevice {
        account_id: peer_account.into(),
        device_id: other.pubkey_hex,
        bundle: Some(recipient.bundle()),
    };
    store
        .ensure_session(&peer, recipient.generate_prekeys(1).unwrap().first())
        .unwrap();
    for _ in 0..70 {
        store
            .prepare(
                account,
                &peer,
                &uuid::Uuid::new_v4().to_string(),
                "durable backlog",
                1,
            )
            .unwrap();
    }
    drop(store);
    let mut machine =
        Machine::open(&directory.path().join("olm.json"), &identity, "fixture").unwrap();
    let now = Instant::now();
    let request = registration(&machine.start(now).unwrap());
    let mut actions = machine
        .device_result(registered(&request, &identity.pubkey_hex), now)
        .unwrap();
    let mut sent = std::collections::HashSet::new();
    for _ in 0..100 {
        let next = actions.into_iter().find_map(|action| match action {
            Action::Request(request) => Some(request),
            _ => None,
        });
        let Some(next) = next else {
            break;
        };
        actions = match next {
            Request::Device(request) => {
                assert!(matches!(
                    request.body,
                    Some(crate::proto::devices::device_request::Body::PrekeyCount(_))
                ));
                machine
                    .device_result(
                        crate::proto::devices::DeviceResult {
                            request_id: request.request_id,
                            outcome: Some(crate::proto::devices::device_result::Outcome::Result(
                                crate::proto::devices::DeviceReply {
                                    body: Some(crate::proto::devices::device_reply::Body::PrekeyCount(
                                        crate::proto::devices::DevicePrekeyCountReply { available: 32 },
                                    )),
                                },
                            )),
                        },
                        now,
                    )
                    .unwrap()
            }
            Request::Delivery(request) => {
                let body = match request.body.unwrap() {
                    crate::proto::devices::to_device_request::Body::Send(_) => {
                        assert!(
                            sent.insert(request.request_id.clone()),
                            "duplicate scheduling in one recovery pass"
                        );
                        crate::proto::devices::to_device_reply::Body::Send(crate::proto::devices::ToDeviceSendReply {
                            delivery_id: uuid::Uuid::new_v4().to_string(),
                            ordinal: "1".into(),
                        })
                    }
                    crate::proto::devices::to_device_request::Body::Pull(_) => {
                        crate::proto::devices::to_device_reply::Body::Pull(crate::proto::devices::ToDevicePullReply {
                            messages: vec![],
                            has_more: false,
                        })
                    }
                    _ => panic!("unexpected recovery request"),
                };
                machine
                    .delivery_result(
                        crate::proto::devices::ToDeviceResult {
                            request_id: request.request_id,
                            outcome: Some(crate::proto::devices::to_device_result::Outcome::Result(
                                crate::proto::devices::ToDeviceReply { body: Some(body) },
                            )),
                        },
                        now,
                    )
                    .unwrap()
            }
        };
    }
    assert_eq!(
        sent.len(),
        70,
        "eligible durable sends beyond the first 64 must be recovered"
    );
}
