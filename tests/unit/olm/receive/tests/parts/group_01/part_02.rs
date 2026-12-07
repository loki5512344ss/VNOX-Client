#[test]
fn receive_persistence_failure_revokes_readiness_stops_and_never_acks() {
    let mut fixture = Fixture::new();
    let directory = fixture._directory.path().join("own");
    std::fs::rename(&directory, fixture._directory.path().join("saved-own")).unwrap();
    std::fs::write(&directory, b"prevent snapshot commit").unwrap();
    let actions = fixture.deliver(fixture.envelope.clone());
    assert!(
        actions
            .iter()
            .any(|action| matches!(action, Action::Unavailable))
    );
    assert!(
        actions
            .iter()
            .any(|action| matches!(action, Action::Warning(message) if message.contains("reopen")))
    );
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, Action::Request(_) | Action::Message(_)))
    );
    assert!(!fixture.machine.is_ready());
    assert!(
        fixture
            .machine
            .tick(fixture.now + Duration::from_secs(3600))
            .unwrap()
            .is_empty()
    );
}
