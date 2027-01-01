//! What happened. Block 1 brings the record of every conversation; here only the one fact the shell itself makes: an action nobody checked.
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const FILE: &str = "not_checked.txt";

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// 2027-01-01T12:00:00Z (the civil date of Howard Hinnant's days algorithm, public domain)
pub fn stamp(secs: u64) -> String {
    let (days, rest) = ((secs / 86400) as i64 + 719_468, secs % 86400);
    let era = days / 146_097;
    let doe = days - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest / 60 % 60, rest % 60)
}

/// One line, never the words of the action: it may hold a secret.
pub fn not_checked(dw: &Path, platform: &str, check: &str, why: &str, stopped: bool) {
    let line = format!("{} {platform} {check} {why} {}\n", stamp(now()), if stopped { "stopped" } else { "went-on" });
    for _ in 0..20 {
        if let Ok(mut file) = OpenOptions::new().append(true).create(true).open(dw.join(FILE)) {
            let _ = file.write_all(line.as_bytes()); // no space left: the answer still goes out
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(3)); // guard.cmd has the file to itself while it writes
    }
}

/// How many actions nobody checked.
pub fn count(dw: &Path) -> usize {
    std::fs::read(dw.join(FILE)).map(|b| b.iter().filter(|c| **c == b'\n').count()).unwrap_or(0)
}
