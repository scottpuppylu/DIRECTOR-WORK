//! What lies in the bin: said at the start of a conversation when it is old or much. Nothing is ever taken out of it from here.
use kit::{Action, Fact, Facts, Fields, Got, Moment, Notice, Source, Weight};
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

pub const OLD_DAYS: u64 = 14;
pub const FULL_BYTES: u64 = 20 * 1024 * 1024 * 1024;
const DAY_MS: u64 = 86_400_000;

pub struct Bin;

fn rows(got: Got<Vec<Fact>>) -> Result<(Vec<Fact>, usize), String> {
    match got {
        Got::All(v) => Ok((v, 0)),
        Got::Nothing => Ok((vec![], 0)),
        Got::Partly(v, bad) => Ok((v, bad.len())),
        Got::Unreadable(why) => Err(why),
    }
}

fn notice(code: &str, about: &str, state: String, fields: &[(&str, String)]) -> Notice {
    Notice { code: code.into(), about: about.into(), state, weight: Weight::Warn, fields: fields.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect::<Fields>() }
}

/// What is to be said at `now` (milliseconds); `there`: does this place of the bin still hold something?
pub fn look(facts: &dyn Facts, about: &str, now: u64, there: impl Fn(&str) -> bool) -> Vec<Notice> {
    let (put, cleared) = match (rows(facts.every("file.binned")), rows(facts.every("file.bin_cleared"))) {
        (Ok(p), Ok(c)) => (p, c),
        (Err(why), _) | (_, Err(why)) => return vec![notice("bin.not_read", about, "unreadable".into(), &[("why", why)])],
    };
    let mut held = BTreeMap::<&str, (u64, u64)>::new();
    for f in &put.0 {
        if let Some(bin) = f.data["bin"].as_str() {
            held.insert(bin, (f.at_ms, f.data["size"].as_u64().unwrap_or(0)));
        }
    }
    held.retain(|bin, _| !cleared.0.iter().any(|c| c.about == *bin) && there(bin));
    let old = held.values().filter(|(at, _)| now.saturating_sub(*at) >= OLD_DAYS * DAY_MS).count();
    let size: u64 = held.values().map(|h| h.1).sum();
    let mut out = vec![];
    if put.1 + cleared.1 > 0 {
        out.push(notice("bin.partly_read", about, (put.1 + cleared.1).to_string(), &[("lines", (put.1 + cleared.1).to_string())]));
    }
    if old > 0 || size >= FULL_BYTES {
        // the state moves in steps, so one more file is not said again
        let state = format!("{}{}", if old > 0 { "old" } else { "" }, if size >= FULL_BYTES { format!("full{}", size / FULL_BYTES) } else { String::new() });
        out.push(notice("bin.to_clear", about, state, &[("places", held.len().to_string()), ("old", old.to_string()), ("size", size.to_string())]));
    }
    out
}

impl Source for Bin {
    fn name(&self) -> &'static str {
        "bin"
    }

    fn open(&self, action: &Action, facts: &dyn Facts) -> Vec<Notice> {
        let Some(project) = action.project.as_ref().filter(|_| action.moment == Moment::SessionStart) else { return vec![] };
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        look(facts, &project.to_string_lossy(), now, |bin| crate::host::fs::symlink_metadata(bin).is_ok())
    }
}
