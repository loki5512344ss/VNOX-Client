#[tokio::test]
async fn supplied_shape_rejection_requires_account_without_tcp_or_retry() {
    let identity = identity();
    for (case, proof) in malformed_supplied_shapes(&identity) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let handle = crate::net::spawn_with_admission(
            identity.clone(),
            crate::net::trust::TrustStore::in_memory(),
            proof,
        );
        handle
            .send(crate::proto::types::NetCommand::Connect {
                address: listener.local_addr().unwrap().to_string(),
                auto_reconnect: true,
            })
            .await;
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            let mut account_required = false;
            loop {
                if let Some(event) = handle.try_recv() {
                    match event {
                        crate::proto::types::NetEvent::AccountRequired => account_required = true,
                        crate::proto::types::NetEvent::Disconnected { will_retry, .. } => {
                            assert!(account_required, "{case}");
                            assert!(!will_retry, "{case}");
                            break;
                        }
                        event => panic!("{case}: unexpected event {event:?}"),
                    }
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect(&case);
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(10), listener.accept())
                .await
                .is_err(),
            "{case}"
        );
        assert!(
            handle.try_recv().is_none(),
            "{case}: unexpected retry event"
        );
    }
}

#[tokio::test]
async fn supplied_shape_optional_metadata_preserves_raw_auth_bytes() {
    let identity = identity();
    let envelope: serde_json::Value =
        serde_json::from_slice(&provided_proof(&identity, 0)).unwrap();
    let claims: serde_json::Value =
        serde_json::from_slice(&hex::decode(envelope["claims"].as_str().unwrap()).unwrap())
            .unwrap();
    for metadata in [
        serde_json::json!({}),
        serde_json::json!({"display_name": null, "avatar_url": null}),
        serde_json::json!({"display_name": "Example", "avatar_url": "/v1/avatars/example"}),
    ] {
        let mut claims = claims.clone();
        claims
            .as_object_mut()
            .unwrap()
            .extend(metadata.as_object().unwrap().clone());
        let raw_claims = serde_json::to_string_pretty(&claims).unwrap();
        let proof = proof_with_claims(&envelope, &raw_claims);
        let proof = format!(" \n{}\n ", String::from_utf8(proof).unwrap()).into_bytes();
        super::validate_supplied_proof(&identity, &proof).unwrap();
        let (mut client, server) = tokio::io::duplex(8192);
        let server = tokio::spawn(fake_server(
            server,
            SigningKey::generate(&mut rand::rng()),
            [9; 32],
            true,
        ));
        super::run_with_proof(
            &mut client,
            &identity,
            &mut 0,
            &[9; 32],
            "h:7600",
            None,
            proof.clone(),
        )
        .await
        .unwrap();
        assert_eq!(server.await.unwrap().0.account_proof, proof);
    }
}

#[test]
fn supplied_shape_accepts_optional_metadata() {
    let identity = identity();
    let envelope: serde_json::Value =
        serde_json::from_slice(&provided_proof(&identity, 0)).unwrap();
    let claims: serde_json::Value =
        serde_json::from_slice(&hex::decode(envelope["claims"].as_str().unwrap()).unwrap())
            .unwrap();
    for metadata in [
        serde_json::json!({}),
        serde_json::json!({"display_name": null, "avatar_url": null}),
        serde_json::json!({"display_name": "Example", "avatar_url": "/v1/avatars/example"}),
    ] {
        let mut claims = claims.clone();
        claims
            .as_object_mut()
            .unwrap()
            .extend(metadata.as_object().unwrap().clone());
        let proof = proof_with_claims(&envelope, &serde_json::to_string_pretty(&claims).unwrap());
        super::validate_supplied_proof(&identity, &proof).unwrap();
    }
}

#[tokio::test]
async fn explicit_proof_reaches_auth_unchanged_without_central_refresh() {
    let identity = identity();
    let proof = provided_proof(&identity, 0);
    let key = SigningKey::generate(&mut rand::rng());
    let (mut client, server) = tokio::io::duplex(8192);
    let server = tokio::spawn(fake_server(server, key, [9; 32], true));
    super::run_with_proof(
        &mut client,
        &identity,
        &mut 0,
        &[9; 32],
        "h:7600",
        None,
        proof.clone(),
    )
    .await
    .unwrap();
    assert_eq!(server.await.unwrap().0.account_proof, proof);
}

#[tokio::test]
async fn invalid_supplied_proofs_fail_before_auth_and_stop_retries() {
    let identity = identity();
    let mut mismatch = identity.clone();
    mismatch.pubkey_hex = crate::crypto::identity::generate("different-key").pubkey_hex;
    let mut proofs = vec![
        Vec::new(),
        b"garbage".to_vec(),
        vec![0; 8193],
        provided_proof(&identity, -601),
        provided_proof(&identity, 60),
        provided_proof(&crate::crypto::identity::generate("other"), 0),
    ];
    let mut value: serde_json::Value =
        serde_json::from_slice(&provided_proof(&identity, 0)).unwrap();
    let mut claims: serde_json::Value =
        serde_json::from_slice(&hex::decode(value["claims"].as_str().unwrap()).unwrap()).unwrap();
    for (key, invalid) in [
        ("audience", serde_json::json!("other")),
        ("version", serde_json::json!(2)),
        ("subject", serde_json::json!(uuid::Uuid::nil().to_string())),
        ("expires_at", serde_json::json!(i64::MAX)),
    ] {
        let mut bad = claims.clone();
        bad[key] = invalid;
        value["claims"] = serde_json::json!(hex::encode(&serde_json::to_vec(&bad).unwrap()));
        proofs.push(serde_json::to_vec(&value).unwrap());
    }
    claims["public_key"] = serde_json::json!(mismatch.pubkey_hex);
    value["claims"] = serde_json::json!(hex::encode(&serde_json::to_vec(&claims).unwrap()));
    let invalid_key = serde_json::to_vec(&value).unwrap();
    for (identity, proof) in proofs
        .into_iter()
        .map(|proof| (&identity, proof))
        .chain(std::iter::once((&mismatch, invalid_key)))
    {
        let (mut client, mut peer) = tokio::io::duplex(8192);
        let mut seq = 0;
        let error = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            super::run_with_proof(
                &mut client,
                identity,
                &mut seq,
                &[9; 32],
                "h:7600",
                None,
                proof,
            ),
        )
        .await
        .unwrap()
        .unwrap_err();
        assert!(
            error
                .downcast_ref::<crate::net::account::SignInRequired>()
                .is_some()
        );
        assert_eq!(seq, 0);
        drop(client);
        let mut bytes = Vec::new();
        tokio::io::AsyncReadExt::read_to_end(&mut peer, &mut bytes)
            .await
            .unwrap();
        assert!(bytes.is_empty());
    }
}

#[tokio::test]
async fn phase1_negotiation_requires_server_advertisement() {
    for supported in [false, true] {
        let caps: Vec<_> = supported
            .then_some(Capability::DeviceDelivery)
            .into_iter()
            .collect();
        let key = SigningKey::generate(&mut rand::rng());
        let (mut client, server) = tokio::io::duplex(8192);
        let server = tokio::spawn(fake_server_caps(
            server,
            key,
            [9; 32],
            (PROTOCOL_VERSION, PROTOCOL_VERSION),
            caps,
            true,
        ));
        let mut outcome = run_for_test(&mut client, &identity(), &mut 0, &[9; 32], "h:7600", None)
            .await
            .unwrap();
        assert_eq!(outcome.device_delivery(), supported);
        assert_eq!(
            outcome
                .client_features()
                .map(|features| features.lnex_phase1),
            supported.then_some(true)
        );
        outcome.capabilities.extend([
            Capability::NodeSettings,
            Capability::ChannelStructure,
            Capability::Forums,
        ]);
        let features = outcome.client_features().unwrap();
        assert!(features.node_settings && features.channel_structure && features.forums);
        assert_eq!(features.lnex_phase1, supported);
        server.await.unwrap();
    }
}
