use super::{DateTime, format_at, same_day_at};

use chrono::FixedOffset;
fn date(value: &str) -> DateTime<FixedOffset> {
    DateTime::parse_from_rfc3339(value).unwrap()
}

#[test]
fn today_is_short_and_older_messages_include_date() {
    let now = date("2026-11-01T15:00:00+01:00");
    assert_eq!(
        format_at(date("2026-11-01T09:05:00+01:00").timestamp_millis(), &now),
        "09:05"
    );
    assert_eq!(
        format_at(date("2026-10-31T09:05:00+01:00").timestamp_millis(), &now),
        "31.10.2026 09:05"
    );
}

#[test]
fn local_timezone_controls_the_day_and_midnight_breaks_grouping() {
    let now = date("2026-11-01T00:10:00+02:00");
    let today = date("2026-10-31T22:05:00Z").timestamp_millis();
    let yesterday = date("2026-10-31T21:59:00Z").timestamp_millis();
    assert_eq!(format_at(today, &now), "00:05");
    assert_eq!(format_at(yesterday, &now), "31.10.2026 23:59");
    assert!(!same_day_at(yesterday, today, &now.timezone()));
    assert!(same_day_at(today, now.timestamp_millis(), &now.timezone()));
}

#[test]
fn malformed_timestamp_does_not_panic_or_invent_a_time() {
    let now = date("2026-11-01T15:00:00+01:00");
    assert_eq!(format_at(i64::MIN, &now), "");
    assert_eq!(format_at(i64::MAX, &now), "");
}
