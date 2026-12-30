//! Times and durations as text.

use jiff::{SignedDuration, ZonedDateTime};

const SECONDS_PER_MINUTE: i64 = 60;
const MINUTES_PER_HOUR: i64 = 60;

/// Returns a time such as `23:30`.
pub fn clock(time: &ZonedDateTime) -> String {
    format!("{:02}:{:02}", time.hour(), time.minute())
}

/// Returns a duration in full, such as `1 h 5 min` or `45 s`. A duration of one
/// minute or more has no seconds. A negative duration counts as zero.
pub fn duration(duration: SignedDuration) -> String {
    let seconds = duration.as_secs().max(0);
    let minutes = seconds / SECONDS_PER_MINUTE;
    match (minutes / MINUTES_PER_HOUR, minutes % MINUTES_PER_HOUR) {
        (0, 0) => format!("{seconds} s"),
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// Returns a duration for the menu bar, such as `1:05` for one hour and five
/// minutes. The text rounds up, so it shows `0:01` in the last minute. A negative
/// duration counts as zero.
pub fn short_duration(duration: SignedDuration) -> String {
    let duration = duration.max(SignedDuration::ZERO);
    let has_rest = duration.as_secs() % SECONDS_PER_MINUTE != 0 || duration.subsec_nanos() != 0;
    let minutes = duration.as_secs() / SECONDS_PER_MINUTE + i64::from(has_rest);
    format!(
        "{}:{:02}",
        minutes / MINUTES_PER_HOUR,
        minutes % MINUTES_PER_HOUR
    )
}

#[cfg(test)]
mod tests {
    use jiff::{civil::date, tz::TimeZone};

    use super::*;

    const fn seconds(seconds: i64) -> SignedDuration {
        SignedDuration::from_secs(seconds)
    }

    #[test]
    fn a_clock_has_24_hours() {
        let at = |hour, minute| {
            let time = date(2026, 1, 5).at(hour, minute, 59, 0);
            clock(&time.to_zoned_datetime(TimeZone::UTC).unwrap())
        };
        assert_eq!(at(0, 0), "00:00");
        assert_eq!(at(9, 5), "09:05");
        assert_eq!(at(23, 30), "23:30");
    }

    #[test]
    fn a_duration_has_seconds_only_below_one_minute() {
        for (value, text) in [
            (-5, "0 s"),
            (0, "0 s"),
            (59, "59 s"),
            (60, "1 min"),
            (119, "1 min"),
            (3_599, "59 min"),
            (3_600, "1 h"),
            (3_900, "1 h 5 min"),
            (90_000, "25 h"),
        ] {
            assert_eq!(duration(seconds(value)), text, "{value} s");
        }
    }

    #[test]
    fn the_short_duration_rounds_up() {
        for (value, text) in [
            (-5, "0:00"),
            (0, "0:00"),
            (1, "0:01"),
            (60, "0:01"),
            (61, "0:02"),
            (3_541, "1:00"),
            (3_900, "1:05"),
            (36_000, "10:00"),
        ] {
            assert_eq!(short_duration(seconds(value)), text, "{value} s");
        }
        assert_eq!(short_duration(SignedDuration::from_millis(60_001)), "0:02");
    }
}
