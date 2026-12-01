
use super::{MAX_BACKOFF_SECS, backoff_delay};

#[test]
fn backoff_grows_and_caps() {
    assert_eq!(backoff_delay(0).as_secs(), 1);
    assert_eq!(backoff_delay(1).as_secs(), 2);
    assert_eq!(backoff_delay(3).as_secs(), 8);
    assert_eq!(backoff_delay(10).as_secs(), MAX_BACKOFF_SECS);
}
