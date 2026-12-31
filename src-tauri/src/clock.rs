//! The time, in the one unit everything here stores and compares.
//!
//! Ages decide what may be suggested, so there is a single reading of the
//! clock rather than one per module. A machine whose clock predates 1970 reads
//! as zero, which makes every file look newer than now: nothing is ever old
//! enough to suggest, which is the safe way to be wrong.

use std::time::{SystemTime, UNIX_EPOCH};

pub const DAY: i64 = 86_400;

/// Seconds since the Unix epoch.
pub fn now_unix() -> i64 {
    unix_seconds(SystemTime::now()).unwrap_or(0)
}

/// The same moment, fine enough to tell what happened right after a look from
/// what happened right before it.
pub fn now_ns() -> i64 {
    unix_ns(SystemTime::now()).unwrap_or(0)
}

/// Nanoseconds since the Unix epoch, when a timestamp has that.
pub fn unix_ns(time: SystemTime) -> Option<i64> {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_nanos()).ok())
}

/// Seconds since the Unix epoch for a filesystem timestamp, when it has one.
pub fn unix_seconds(time: SystemTime) -> Option<i64> {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
}

/// The local year and month a file belongs to, as `2026-12`.
pub fn local_month(seconds: i64) -> Option<String> {
    let when = jiff::Timestamp::from_second(seconds).ok()?;
    Some(
        when.to_zoned_datetime(jiff::tz::TimeZone::system())
            .strftime("%Y-%m")
            .to_string(),
    )
}

/// A plain UTC reading for reports printed in a terminal.
pub fn utc_minutes(seconds: i64) -> String {
    jiff::Timestamp::from_second(seconds)
        .map(|t| t.strftime("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_else(|_| seconds.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_before_the_epoch_is_unknown_rather_than_ancient() {
        let early = UNIX_EPOCH - std::time::Duration::from_secs(60);
        assert_eq!(unix_seconds(early), None);
    }

    #[test]
    fn reports_print_utc() {
        assert_eq!(utc_minutes(0), "1970-01-01 00:00 UTC");
        assert_eq!(utc_minutes(1_798_675_200), "2026-12-31 00:00 UTC");
    }
}
