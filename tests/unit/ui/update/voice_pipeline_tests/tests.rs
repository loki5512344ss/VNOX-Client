use super::pipeline_should_stop;

#[test]
fn deleted_room_stops_the_microphone() {
    assert!(pipeline_should_stop(None, Some("a")));
}

#[test]
fn moving_to_another_room_stops_the_old_pipeline() {
    assert!(pipeline_should_stop(Some("b"), Some("a")));
}

#[test]
fn matching_room_or_no_pipeline_is_left_alone() {
    assert!(!pipeline_should_stop(Some("a"), Some("a")));
    assert!(!pipeline_should_stop(None, None));
    assert!(!pipeline_should_stop(Some("a"), None));
}
