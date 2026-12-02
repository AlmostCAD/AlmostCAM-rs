//! The shop's own day and time, as the classic program prints them: the PC's local time
//! zone (Python's `datetime.now()` and `logging`'s `asctime`). The labels' and the
//! remnants' day, a report's day and clock time and the log's lines are local; the stamps
//! the stores and the snapshot keep (`saved_utc`, `generated`, the diagnostics package) stay
//! UTC, as the classic program keeps them.
//!
//! Tests pin the zone with [`pin_offset`] (in-process) or the `TZ` variable (a started
//! program on Unix), so a day never rests on where the tests run.

use chrono::{Local, Offset, TimeZone};
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// No pin: the machine's own zone.
const UNPINNED: i64 = i64::MIN;

static PINNED: AtomicI64 = AtomicI64::new(UNPINNED);

/// Pin this process's zone to a fixed offset (seconds east of UTC) - for tests; `None`
/// gives the machine's zone back.
pub fn pin_offset(secs_east: Option<i32>) {
    PINNED.store(secs_east.map_or(UNPINNED, i64::from), Ordering::SeqCst);
}

/// Seconds east of UTC at the given moment (seconds since 1970): the pinned offset, else
/// the machine's zone at that moment (summer time included).
pub fn offset_at(unix_secs: i64) -> i32 {
    let p = PINNED.load(Ordering::SeqCst);
    if p != UNPINNED {
        return p as i32;
    }
    Local.timestamp_opt(unix_secs, 0).single().map_or(0, |t| t.offset().fix().local_minus_utc())
}

/// Now: (seconds since 1970, milliseconds).
fn now() -> (i64, u32) {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    (d.as_secs() as i64, d.subsec_millis())
}

/// The wall clock in a zone: (year, month, day, hour, minute, second).
pub fn wall(unix_secs: i64, offset: i32) -> (i64, u32, u32, u32, u32, u32) {
    let t = unix_secs + i64::from(offset);
    let (y, m, d) = crate::job_out::civil_from_days(t.div_euclid(86_400));
    let s = t.rem_euclid(86_400) as u32;
    (y, m, d, s / 3600, s / 60 % 60, s % 60)
}

/// A day as the shop writes it: "11/30/2026".
pub fn day_at(unix_secs: i64, offset: i32) -> String {
    let (y, m, d, ..) = wall(unix_secs, offset);
    format!("{m:02}/{d:02}/{y:04}")
}

/// A clock time as a report prints it: "1:05 PM" (`%I:%M %p` with the leading 0 dropped).
pub fn clock_at(unix_secs: i64, offset: i32) -> String {
    let (.., h, mi, _) = wall(unix_secs, offset);
    let h12 = if h % 12 == 0 { 12 } else { h % 12 };
    format!("{h12}:{mi:02} {}", if h < 12 { "AM" } else { "PM" })
}

/// A log line's time: "2026-11-30 12:34:56,789".
pub fn log_stamp_at(unix_secs: i64, millis: u32, offset: i32) -> String {
    let (y, m, d, h, mi, s) = wall(unix_secs, offset);
    format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}:{s:02},{millis:03}")
}

/// Today, local: "11/30/2026".
pub fn today() -> String {
    let (s, _) = now();
    day_at(s, offset_at(s))
}

/// The time now, local: "1:05 PM".
pub fn clock() -> String {
    let (s, _) = now();
    clock_at(s, offset_at(s))
}

/// Now, local, as a log line starts: "2026-11-30 12:34:56,789".
pub fn log_stamp() -> String {
    let (s, ms) = now();
    log_stamp_at(s, ms, offset_at(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2026-11-30 03:30:00 UTC
    const T: i64 = 1_796_009_400;

    #[test]
    fn a_day_and_a_time_are_read_in_the_zone() {
        assert_eq!(crate::job_out::iso_of_unix(T), "2026-11-30T03:30:00Z");
        assert_eq!(day_at(T, 0), "11/30/2026");
        assert_eq!(day_at(T, -6 * 3600), "11/29/2026");
        assert_eq!(clock_at(T, 0), "3:30 AM");
        assert_eq!(clock_at(T, -6 * 3600), "9:30 PM");
        assert_eq!(clock_at(T, -3 * 3600 - 1800), "12:00 AM");
        assert_eq!(clock_at(T + 9 * 3600, -30 * 60), "12:00 PM");
        assert_eq!(log_stamp_at(T, 7, -5 * 3600), "2026-11-29 22:30:00,007");
        assert_eq!(log_stamp_at(T, 789, 14 * 3600), "2026-11-30 17:30:00,789");
        // a year turns over in the zone, not in UTC
        assert_eq!(day_at(1_798_765_200, -8 * 3600), "12/31/2026");
        assert_eq!(day_at(1_798_765_200, 0), "01/01/2027");
    }

    #[test]
    fn a_pinned_zone_is_the_one_used() {
        pin_offset(Some(-6 * 3600));
        assert_eq!(offset_at(T), -6 * 3600);
        let (s, _) = now();
        let d = today();
        assert!(d == day_at(s, -6 * 3600) || d == day_at(s + 5, -6 * 3600));
        pin_offset(None);
    }
}
