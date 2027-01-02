//! dw wake: when the work goes on, in the two lines the look before a stop reads (RESET_AT and WAKE_AT in the wake file). The time comes from the platform, never from a guess.
//! It writes the time down; it starts nothing by itself, and says so.
use crate::Words;
use crate::disk::{json, place, put, read};
use crate::when;
use serde_json::Value;
use std::path::Path;

/// Minutes until somebody looks again when no time is known.
const LOOK_AGAIN: i64 = 30;
const MOST_MARGIN: i64 = 60;

/// The lines for WINDOW. RESET: the time the platform gives, None when it gives none or one that has passed.
pub fn lines(window: &str, reset: Option<i64>, now: i64, margin: i64, ahead: Option<i64>) -> Vec<String> {
    let local = |at: i64| ahead.map_or(String::new(), |z| format!(" local={}", when::local(at, z)));
    let Some(reset) = reset.filter(|r| *r > now) else {
        let at = now + LOOK_AGAIN * 60;
        return vec![format!("RESET_AT: UNKNOWN window={window}"), format!("WAKE_AT: {} window={window} poll={LOOK_AGAIN}m{}", when::utc(at), local(at))];
    };
    let at = reset + margin * 60;
    vec![format!("RESET_AT: {} window={window}{}", when::utc(reset), local(reset)), format!("WAKE_AT: {} window={window}{}", when::utc(at), local(at))]
}

/// Is LINE one of ours, and for which window? "- " or "* " may stand before it.
fn ours(line: &str) -> Option<(bool, &str, &str)> {
    let t = line.trim_start();
    let t = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).unwrap_or(t).trim_start();
    let (reset, rest) = t.strip_prefix("RESET_AT:").map(|r| (true, r)).or_else(|| t.strip_prefix("WAKE_AT:").map(|r| (false, r)))?;
    Some((reset, rest.split_whitespace().next()?, rest.split_whitespace().find_map(|w| w.strip_prefix("window="))?))
}

/// OLD with the lines of WINDOW taken out and NEW behind it; every other line stays as it is, with its line ends.
pub fn with(old: &str, window: &str, new: &[String]) -> String {
    let end = if old.contains("\r\n") { "\r\n" } else { "\n" };
    let keep = old.lines().filter(|l| ours(l).is_none_or(|(_, _, w)| w != window)).map(str::to_string);
    keep.chain(new.iter().cloned()).map(|l| l + end).collect()
}

/// Minutes after the reset: what was asked for, the project's own rule (from 1), its settings (from 2), else 2. A number that cannot be is an error, not another number.
pub fn margin(asked: Option<&str>, conf: &Value) -> Result<i64, String> {
    let rule = conf.get("project_rules").and_then(Value::as_array).into_iter().flatten().find(|r| r.get("rule").and_then(Value::as_str) == Some("wake_margin"));
    let set = conf.pointer("/runtime/stop_gate/wake_margin_min").filter(|v| !v.is_null());
    let (text, least, from) = if let Some(a) = asked {
        (a.to_string(), 1, "--margin")
    } else if let Some(r) = rule {
        (r.get("use").and_then(Value::as_str).unwrap_or("").to_string(), 1, "project_rules 的 wake_margin")
    } else if let Some(v) = set {
        (v.to_string(), 2, "runtime.stop_gate.wake_margin_min")
    } else {
        return Ok(2);
    };
    let bare = text.trim().trim_end_matches("分鐘").trim_end_matches('分').trim_end_matches("min").trim_end_matches('m').trim();
    bare.parse::<i64>().ok().filter(|n| (least..=MOST_MARGIN).contains(n)).ok_or_else(|| format!("{from} 要寫 {least} 到 {MOST_MARGIN} 分鐘，現在是「{text}」。沒有寫任何時間"))
}

pub fn wake(words: &Words) -> Result<(String, i32), String> {
    let at = place(Path::new(words.get("--project").unwrap_or(".")), words.get("--director").map(Path::new))?;
    let conf = json(&at.director.join("director_work.json"))?.unwrap_or_default();
    let name = conf.pointer("/runtime/stop_gate/wake_file").and_then(Value::as_str).unwrap_or("RESUME_STATE.md");
    let file = at.director.join(name);
    let bytes = read(&file)?.unwrap_or_default();
    let old = String::from_utf8(bytes).map_err(|_| format!("{} 不是 UTF-8 的文字檔，沒有動它", file.display()))?;
    let (now, ahead) = (when::now(), when::zone(&at.project));
    let Some(window) = words.get("--window") else {
        if ["--reset", "--at", "--margin", "--off"].iter().any(|w| words.has(w)) {
            return Err("少了 --window：寫是哪一個額度，例如 --window 5h 或 --window week".into());
        }
        let rows: Vec<String> = old.lines().filter_map(|l| ours(l).filter(|o| !o.0)).map(|(_, t, w)| match when::read(t, ahead) {
            Some(s) if s > now => format!("{w}：{}，還有 {} 分鐘", ahead.map_or_else(|| when::utc(s), |z| when::local(s, z)), (s - now) / 60),
            Some(s) => format!("{w}：{} 已經過了", ahead.map_or_else(|| when::utc(s), |z| when::local(s, z))),
            None => format!("{w}：{t} 看不懂是什麼時間"),
        }).collect();
        return Ok((format!("{}\nDW_WAKE: {} 個時間（{name}）", if rows.is_empty() { "沒有記下任何回來的時間".into() } else { rows.join("\n") }, rows.len()), 0));
    };
    if window.is_empty() || !window.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_') {
        return Err("--window 只能用英文字母、數字、- 和 _".into());
    }
    let new = match (words.get("--reset"), words.get("--at"), words.has("--off")) {
        (Some(v), None, false) => lines(window, when::read(v, ahead), now, margin(words.get("--margin"), &conf)?, ahead),
        (None, Some(v), false) => {
            let t = when::read(v, ahead).ok_or_else(|| format!("看不懂「{v}」是什麼時間：寫成 2027-01-02T15:00+08:00"))?;
            if t <= now {
                return Err(format!("{} 已經過了，沒有寫", when::utc(t)));
            }
            vec![format!("WAKE_AT: {} window={window}{}", when::utc(t), ahead.map_or(String::new(), |z| format!(" local={}", when::local(t, z))))]
        }
        (None, None, true) => Vec::new(),
        _ => return Err("--reset 平台給的重置時間、--at 你要的時間、--off 拿掉，三個選一個".into()),
    };
    put(&file, with(&old, window, &new).as_bytes())?;
    let tail = match new.last() {
        None => format!("DW_WAKE: OK {window} 的時間拿掉了"),
        Some(l) if l.contains(" poll=") => format!("平台沒有給重置時間（或給的已經過了），所以 {LOOK_AGAIN} 分鐘後再看一次，不猜\nDW_WAKE: OK 記在 {name}"),
        Some(_) => format!("DW_WAKE: OK 記在 {name}"),
    };
    let note = if new.is_empty() { "" } else { "這只是把時間寫下來：到時候要對話還開著、或你自己用平台的計時器叫，才會繼續；程式關掉就不會自己回來，下次開場會提醒\n" };
    Ok((format!("{}{note}{tail}", new.iter().map(|l| format!("{l}\n")).collect::<String>()), 0))
}
