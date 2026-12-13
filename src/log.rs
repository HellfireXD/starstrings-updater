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
    }
}
