//! Times as the wake lines and the notes of 6.2.0 write them. Days: Howard Hinnant, public domain. To be taken from dw-sys when this part stands beside it.
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// Minutes this computer is ahead of UTC. git knows it, the standard library does not. None: nobody says.
pub fn zone(at: &Path) -> Option<i64> {
    let who = crate::disk::git_ok(at, &["-c", "user.name=x", "-c", "user.email=x@example.com", "var", "GIT_COMMITTER_IDENT"])?;
    let zone = who.trim().rsplit(' ').next()?;
    let part = |r: std::ops::Range<usize>| zone.get(r).and_then(|t| t.parse::<i64>().ok());
    Some((part(1..3)? * 60 + part(3..5)?) * if zone.starts_with('-') { -1 } else { 1 })
}

pub fn date(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, doy - (153 * mp + 2) / 5 + 1)
}

/// Days since 1970; None: there is no such day.
pub fn days(y: i64, m: i64, d: i64) -> Option<i64> {
    let yy = if m <= 2 { y - 1 } else { y };
    let era = yy.div_euclid(400);
    let (yoe, doy) = (yy - era * 400, (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1);
    let n = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    ((1..=12).contains(&m) && date(n) == (y, m, d)).then_some(n)
}

/// 2027-01-02T01:02:03Z
pub fn utc(secs: i64) -> String {
    let ((y, m, d), s) = (date(secs.div_euclid(86400)), secs.rem_euclid(86400));
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60)
}

/// 2027-01-02T09:02+08:00 for a place AHEAD minutes in front of UTC
pub fn local(secs: i64, ahead: i64) -> String {
    let text = utc(secs + ahead * 60);
    format!("{}{}{:02}:{:02}", text.get(..16).unwrap_or(""), if ahead < 0 { '-' } else { '+' }, ahead.abs() / 60, ahead.abs() % 60)
}

/// The number at the beginning of TEXT, LEAST to MOST digits of it, and what stands behind.
pub fn number(text: &str, least: usize, most: usize) -> Option<(i64, &str)> {
    let n = text.bytes().take(most).take_while(u8::is_ascii_digit).count();
    (n >= least).then(|| text.split_at(n)).and_then(|(a, b)| Some((a.parse().ok()?, b)))
}

/// A time at the beginning of TEXT, and what stands behind it: 2026-12-04 15:00, 2026-12-04T15:00:00Z, .. +08:00. One without a zone is of a place AHEAD minutes in front.
fn iso(text: &str, ahead: Option<i64>) -> Option<(i64, &str)> {
    let (y, t) = number(text, 4, 4)?;
    let (m, t) = number(t.strip_prefix('-')?, 2, 2)?;
    let (d, t) = number(t.strip_prefix('-')?, 2, 2)?;
    let (h, t) = number(t.strip_prefix(['T', ' '])?, 1, 2)?;
    let (min, mut t) = number(t.strip_prefix(':')?, 2, 2)?;
    let mut s = 0;
    if let Some((n, rest)) = t.strip_prefix(':').and_then(|r| number(r, 2, 2)) {
        (s, t) = (n, rest);
        if let Some((_, rest)) = t.strip_prefix('.').and_then(|r| number(r, 1, 9)) {
            t = rest;
        }
    }
    let z = t.strip_prefix(' ').unwrap_or(t);
    let shift = |t: &str, sign: i64| -> Option<(i64, usize)> {
        let (a, r) = number(t, 2, 2)?;
        let (b, r) = number(r.strip_prefix(':').unwrap_or(r), 2, 2)?;
        Some((sign * (a * 60 + b), r.len()))
    };
    let said = if let Some(r) = z.strip_prefix('Z') { Some((0, r.len())) } else if let Some(r) = z.strip_prefix('+') { shift(r, 1) } else { z.strip_prefix('-').and_then(|r| shift(r, -1)) };
    let (zone, rest) = match said {
        Some((zone, left)) => (zone, text.get(text.len() - left..)?),
        None => (ahead?, t),
    };
    (h < 24 && min < 60 && s < 61).then_some(())?;
    Some((days(y, m, d)? * 86400 + h * 3600 + min * 60 + s - zone * 60, rest))
}

/// 10 digits: seconds; 13: milliseconds.
fn unix(text: &str) -> Option<(i64, &str)> {
    let n = text.bytes().take_while(u8::is_ascii_digit).count();
    let (value, rest) = number(text, 10, 13)?;
    match n { 10 => Some((value, rest)), 13 => Some((value / 1000, rest)), _ => None }
}

/// The time VALUE is, or the first one that stands in it: a platform gives a number, a time, or a sentence with one in it. None: there is none; nothing is guessed.
pub fn read(value: &str, ahead: Option<i64>) -> Option<i64> {
    let v = value.trim();
    if let Some((at, _)) = iso(v, ahead).or_else(|| unix(v)).filter(|(_, rest)| rest.is_empty()) {
        return Some(at);
    }
    let first = |f: &dyn Fn(&str) -> Option<i64>| {
        let mut before = ' ';
        v.char_indices().find_map(|(n, c)| {
            let old = std::mem::replace(&mut before, c);
            if c.is_ascii_digit() && !old.is_ascii_digit() { f(v.get(n..)?) } else { None }
        })
    };
    first(&|t| iso(t, ahead).map(|x| x.0)).or_else(|| first(&|t| unix(t).map(|x| x.0)))
}
