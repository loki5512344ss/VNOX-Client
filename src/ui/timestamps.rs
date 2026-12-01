//! Message timestamps are milliseconds since Unix epoch, displayed in the local timezone.
use chrono::{DateTime, TimeZone};

pub fn format_at<T: TimeZone>(timestamp: i64, now: &DateTime<T>) -> String
where
    T::Offset: std::fmt::Display,
{
    let Some(message) = now.timezone().timestamp_millis_opt(timestamp).single() else {
        return String::new();
    };
    let pattern = if message.date_naive() == now.date_naive() {
        "%H:%M"
    } else {
        "%d.%m.%Y %H:%M"
    };
    message.format(pattern).to_string()
}

pub fn same_day_at<T: TimeZone>(first: i64, second: i64, zone: &T) -> bool {
    match (
        zone.timestamp_millis_opt(first).single(),
        zone.timestamp_millis_opt(second).single(),
    ) {
        (Some(first), Some(second)) => first.date_naive() == second.date_naive(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/ui__timestamps__tests.rs"
    ));
}
