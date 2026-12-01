use super::{BroadcastManager, CaptureFeed, ICE, STOP, Tracks};

#[test]
fn signalling_overflow_discards_stale_offers_and_retains_stop() {
    let mut manager = BroadcastManager::default();
    manager.set_scope("publisher", Some("voice"));
    let feed = CaptureFeed::default();
    let id = manager
        .publish(&feed, Tracks::default())
        .expect("explicit publish");
    manager.outgoing.clear(); // START already handed to authenticated networking.
    for _ in 0..129 {
        manager.enqueue(
            ICE,
            &id,
            "viewer",
            "candidate:fixture",
            0,
            Tracks::default(),
        );
    }
    assert!(!manager.publication_pending());
    let controls: Vec<_> = manager.outgoing.drain(..).collect();
    assert_eq!(controls.len(), 1);
    assert_eq!(controls[0].action, STOP);
    assert_eq!(controls[0].share_id, id);
}
#[test]
fn overflow_preserves_queued_cleanup_for_previous_lifecycle() {
    let mut manager = BroadcastManager::default();
    manager.set_scope("publisher", Some("voice"));
    let feed = CaptureFeed::default();
    let old = manager
        .publish(&feed, Tracks::default())
        .expect("first publish");
    manager.outgoing.clear();
    manager.stop_publishing();
    let new = manager
        .publish(&feed, Tracks::default())
        .expect("next publish");
    for _ in 0..127 {
        manager.enqueue(
            ICE,
            &new,
            "viewer",
            "candidate:fixture",
            0,
            Tracks::default(),
        );
    }
    let stops: std::collections::HashSet<_> = manager
        .outgoing
        .iter()
        .filter(|control| control.action == STOP)
        .map(|control| control.share_id.clone())
        .collect();
    assert!(stops.contains(&old) && stops.contains(&new));
    assert!(!manager.publication_pending());
}
