//! ISO 8601 / RFC 3339 timestamp formatting without pulling in `chrono`.
//!
//! The wire format only needs second-precision UTC strings
//! (`YYYY-MM-DDTHH:MM:SSZ`), and every handler that stamps a `timestamp`
//! field calls the same `iso8601_now()` helper. If a future feature ever
//! needs sub-second resolution or wall-clock arithmetic, promote to
//! `chrono` or `jiff` — the call sites are few and the swap is trivial.

use std::time::{SystemTime, UNIX_EPOCH};

/// Format `now` as `YYYY-MM-DDTHH:MM:SSZ` (UTC).
pub fn iso8601_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix_secs(secs)
}

/// Format a raw Unix timestamp (seconds since 1970-01-01 UTC). Exposed
/// (`pub(crate)`) so the unit tests below can pin to deterministic
/// inputs without mocking `SystemTime`.
pub(crate) fn format_unix_secs(mut secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    secs %= 86_400;
    let h = secs / 3_600;
    let m = (secs % 3_600) / 60;
    let s = secs % 60;
    let (y, mo, d) = days_to_ymd(days);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

/// Civil-from-days algorithm (Howard Hinnant, public domain).
fn days_to_ymd(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let y = y + (m <= 2) as i64;
    (y as i32, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_shape_anchors() {
        assert_eq!(format_unix_secs(0), "1970-01-01T00:00:00Z");
        // 2026-04-11 00:00:00 UTC = 1_775_865_600
        assert_eq!(format_unix_secs(1_775_865_600), "2026-04-11T00:00:00Z");
    }

    #[test]
    fn iso8601_now_produces_parseable_shape() {
        let s = iso8601_now();
        assert_eq!(s.len(), 20);
        assert!(s.ends_with('Z'));
        assert_eq!(s.as_bytes()[4], b'-');
        assert_eq!(s.as_bytes()[7], b'-');
        assert_eq!(s.as_bytes()[10], b'T');
        assert_eq!(s.as_bytes()[13], b':');
        assert_eq!(s.as_bytes()[16], b':');
    }
}
