#[test]
fn three_directory_timeouts_fail_the_message_without_stopping_other_conversations() {
    let (_dir, mut machine, now) = ready();
    let id = uuid::Uuid::new_v4().to_string();
    machine.send(PEER, &id, "will time out", 1, now).unwrap();
    for second in [10, 12, 22, 26] {
        machine.tick(now + Duration::from_secs(second)).unwrap();
    }
    let actions = machine.tick(now + Duration::from_secs(36)).unwrap();
    assert!(actions.iter().any(|action| matches!(action, Action::Failed { id: failed, reason: proto::types::OlmSendFailure::Timeout, .. } if failed == &id)));
    assert!(machine.is_ready());
}
