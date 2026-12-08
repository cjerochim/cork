//! The live lines a running team prints (HANDOFF 26.7): `HH:MM  text`,
//! local time, no prefix.

use std::time::{SystemTime, UNIX_EPOCH};

/// Milliseconds since the epoch as local `HH:MM`.
pub fn clock(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    #[cfg(unix)]
    {
        let t = secs as libc::time_t;
        // SAFETY: localtime_r writes only into `tm`, which outlives the call.
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        if !unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
            return format!("{:02}:{:02}", tm.tm_hour, tm.tm_min);
        }
    }
    let day = secs.rem_euclid(86_400);
    format!("{:02}:{:02}", day / 3600, day % 3600 / 60)
}

/// Milliseconds since the epoch as local `YYYY-MM-DD HH:MM:SS`.
pub fn stamp(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    #[cfg(unix)]
    {
        let t = secs as libc::time_t;
        // SAFETY: localtime_r writes only into `tm`, which outlives the call.
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        if !unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
            return format!(
                "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
                tm.tm_year + 1900,
                tm.tm_mon + 1,
                tm.tm_mday,
                tm.tm_hour,
                tm.tm_min,
                tm.tm_sec
            );
        }
    }
    format!("{} UTC", clock(ms))
}

/// Now, as `clock` reads it.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// One live line on stderr: `HH:MM  text`.
pub fn say(text: impl std::fmt::Display) {
    eprintln!("{}  {text}", clock(now_ms()));
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_clock_reads_hours_and_minutes() {
        let c = super::clock(super::now_ms());
        assert_eq!(c.len(), 5);
        assert_eq!(&c[2..3], ":");
    }
}
