//! Tiny run log at `%LOCALAPPDATA%\StarStringsUpdater\last-run.log`
//! (overwritten on every run) to make problems diagnosable.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

static PATH: OnceLock<PathBuf> = OnceLock::new();

pub fn init() {
    let dir = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("StarStringsUpdater");
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("last-run.log");
    let _ = fs::write(&path, format!("StarStrings Updater {}\r\n", env!("CARGO_PKG_VERSION")));
    let _ = PATH.set(path);
}

pub fn log(msg: &str) {
    if let Some(path) = PATH.get() {
        if let Ok(mut f) = OpenOptions::new().append(true).create(true).open(path) {
            let _ = write!(f, "[{}] {}\r\n", format_datetime(unix_now()), msg.replace('\n', " | "));
        }
    }
}

pub fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// (year, month, day) for a count of days since 1970-01-01 (proleptic Gregorian).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, d)
}

/// Days since 1970-01-01 for a civil date (inverse of `civil_from_days`).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Unix time of a GitHub timestamp such as `2026-12-19T01:05:40Z`.
pub fn parse_utc(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?, n(17..19)?);
    ((1..=12).contains(&mo) && (1..=31).contains(&d) && h < 24 && mi < 60 && se < 61)
        .then(|| days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + se)
}

/// Today's date in the user's local time zone as `YYYYMMDD`.
pub fn local_date_compact() -> String {
    let mut st = crate::ffi::SystemTime { year: 0, month: 0, day_of_week: 0, day: 0, hour: 0, minute: 0, second: 0, millis: 0 };
    unsafe {
        crate::ffi::GetLocalTime(&mut st);
    }
    format!("{:04}{:02}{:02}", st.year, st.month, st.day)
}

pub fn format_date(secs: i64) -> String {
    let (y, m, d) = civil_from_days(secs.div_euclid(86_400));
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn format_datetime(secs: i64) -> String {
    let t = secs.rem_euclid(86_400);
    format!("{} {:02}:{:02}:{:02} UTC", format_date(secs), t / 3600, t % 3600 / 60, t % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(format_date(0), "1970-01-01");
        assert_eq!(format_datetime(951_782_400 + 3661), "2000-02-29 01:01:01 UTC");
        assert_eq!(format_date(1_798_000_000), "2026-12-23");
        assert_eq!(parse_utc("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_utc("2000-02-29T01:01:01Z"), Some(951_782_400 + 3661));
        let (a, b) = (parse_utc("2026-12-19T01:05:40Z").unwrap(), parse_utc("2026-12-19T00:47:14Z").unwrap());
        assert_eq!(a - b, 18 * 60 + 26);
        assert_eq!(parse_utc("nonsense"), None);
        assert_eq!(parse_utc(""), None);
    }
}
