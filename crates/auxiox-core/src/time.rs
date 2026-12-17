//! Timestamps are stored as Unix milliseconds (INTEGER) and exposed as RFC 3339.

use ::time::OffsetDateTime;
use ::time::macros::format_description;

/// Current time in Unix milliseconds.
pub fn now_ms() -> i64 {
    (OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64
}

/// RFC 3339 string for a Unix-millisecond timestamp, in UTC with exactly three fraction
/// digits ("2026-12-17T13:26:22.000Z"), so timestamps also sort correctly as text.
pub fn to_rfc3339(ms: i64) -> String {
    let format = format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z");
    OffsetDateTime::from_unix_timestamp_nanos(ms as i128 * 1_000_000)
        .ok()
        .and_then(|t| t.format(&format).ok())
        .unwrap_or_default()
}

pub const DAY_MS: i64 = 24 * 60 * 60 * 1000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_epoch() {
        assert_eq!(to_rfc3339(0), "1970-01-01T00:00:00.000Z");
        assert!(now_ms() > 1_700_000_000_000);
    }

    #[test]
    fn later_times_sort_later_as_text() {
        // Whole seconds and trailing zeros keep their digits: ".000Z" < ".001Z" < ".510Z".
        let times = [1_000, 1_001, 1_500, 1_510, 2_000];
        let text: Vec<_> = times.iter().map(|&ms| to_rfc3339(ms)).collect();
        assert!(text.is_sorted(), "{text:?}");
        assert_eq!(to_rfc3339(1_510), "1970-01-01T00:00:01.510Z");
    }
}
