//! dw tidy: how long is what every conversation reads at its start, and the old, finished parts of a RESUME_STATE.md moved word for word into RESUME_HISTORY_<day>.md.
//! Nothing is shortened or summed up. What is not marked as done, has no day, or stands under a protected heading stays; when in doubt nothing moves.
use crate::Words;
use crate::disk::{Place, json, place, put, read, sha};
use crate::when;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

const INDEX: &str = "> RESUME_ARCHIVED:";
const PROTECT: [&str; 8] = ["現況", "未結", "OPEN", "BLOCKED", "TODO", "待辦", "IN_FLIGHT", "DO_NOT_REPEAT"];
/// What all files read at the start may have together, and a rule file by itself (lines): past that a model follows its rules less well.
const ALL: usize = 24 * 1024;
const RULE_LINES: usize = 200;

pub struct Limits {
    pub bytes: usize,
    pub line: usize,
    pub keep: usize,
    pub protect: Vec<String>,
    /// the project decides by day and number alone
    pub all_done: bool,
    /// the project's own marks for "done"
    pub marks: Vec<String>,
}

pub fn limits(conf: &Value) -> Limits {
    let set = |k: &str, or: usize| conf.pointer(&format!("/resume/{k}")).and_then(Value::as_u64).filter(|n| *n > 0).and_then(|n| usize::try_from(n).ok()).unwrap_or(or);
    let words = conf.pointer("/resume/protect_headings").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).filter(|w| !w.trim().is_empty()).map(str::to_string).collect());
    let own = conf.get("project_rules").and_then(Value::as_array).into_iter().flatten().find(|r| r.get("rule").and_then(Value::as_str) == Some("archive_done"))
        .and_then(|r| r.get("use")).and_then(Value::as_str).unwrap_or("").to_string();
    Limits { bytes: set("max_bytes", 20480), line: set("max_line_bytes", 4096), keep: set("keep_recent", 10), protect: words.unwrap_or_else(|| PROTECT.map(str::to_string).to_vec()),
        all_done: own.to_lowercase() == "off", marks: own.split(['、', ',', '，']).map(str::trim).filter(|w| !w.is_empty()).map(str::to_string).collect() }
}

type Day = (i64, i64, i64);

/// The latest day written in full: 2026-12-31, 2026/12/31, 2026.12.31 or 20261231.
pub fn day_in(text: &str) -> Option<Day> {
    let (mut best, mut before, mut from) = (None, ' ', 0);
    for (n, c) in text.char_indices() {
        let old = std::mem::replace(&mut before, c);
        let Some(here) = text.get(n..).filter(|t| n >= from && t.starts_with("20") && !old.is_ascii_digit()) else { continue };
        let found = when::number(here, 4, 4).and_then(|(y, t)| {
            let sep = t.chars().next().filter(|c| matches!(c, '-' | '/' | '.'));
            let (m, d, t) = if let Some(s) = sep {
                let (m, t) = when::number(t.get(1..)?, 1, 2)?;
                let (d, t) = when::number(t.strip_prefix(s)?, 1, 2)?;
                (m, d, t)
            } else {
                let (m, t) = when::number(t, 2, 2)?;
                let (d, t) = when::number(t, 2, 2)?;
                (m, d, t)
            };
            (!t.starts_with(|c: char| c.is_ascii_digit())).then(|| ((y, m, d), text.len() - t.len()))
        });
        if let Some((day, end)) = found {
            from = end;
            if when::days(day.0, day.1, day.2).is_some() && best.is_none_or(|b| day > b) {
                best = Some(day);
            }
        }
    }
    best
}

fn mark(c: char) -> bool {
    c.is_whitespace() || ">*_`#+-".contains(c)
}

/// What stands behind "12. " or "3) ".
fn counted(t: &str) -> Option<&str> {
    when::number(t, 1, 3).and_then(|(_, r)| r.strip_prefix(['.', ')'])).map(str::trim_start)
}

/// A line without the signs, bullets and numbers it begins with.
fn lead(line: &str) -> &str {
    let t = line.trim_start_matches(mark);
    counted(t).unwrap_or(t)
}

/// Every place where a day at the beginning of T can end: "(2026-12-31 10:00) - ".
fn behind_day(t: &str) -> Vec<&str> {
    let mut out = vec![t];
    let inner = t.strip_prefix(['(', '（', '[']).unwrap_or(t);
    let Some((_, r)) = when::number(inner, 4, 4).filter(|(y, _)| (2000..2100).contains(y)) else { return out };
    let sep = |t| str::strip_prefix(t, ['-', '/', '.']).unwrap_or(t);
    for a in [2, 1] {
        for b in [2, 1] {
            let Some(r) = when::number(sep(r), a, a).and_then(|(_, r)| when::number(sep(r), b, b)).map(|(_, r)| r) else { continue };
            let clock = r.strip_prefix([' ', 'T']).and_then(|c| when::number(c, 2, 2)).and_then(|(_, c)| when::number(c.strip_prefix(':')?, 2, 2)).map(|(_, c)| c);
            for r in clock.into_iter().chain([r]) {
                let r = r.strip_prefix([')', '）', ']']).unwrap_or(r);
                out.push(r.trim_start_matches(|c: char| c.is_whitespace() || ":：*_-".contains(c)));
            }
        }
    }
    out
}

/// "[x] .." or "DONE: ..", behind a bullet, a number and a day.
fn says_done(line: &str) -> bool {
    let t = line.trim_start_matches(mark);
    counted(t).into_iter().chain([t]).flat_map(behind_day).any(|t| {
        t.starts_with("[x]") || t.starts_with("[X]") || t.strip_prefix("DONE").is_some_and(|r| r.chars().next().is_none_or(|c| c.is_whitespace() || ":：,，;；.。、|*_`）)]".contains(c)))
    })
}

fn protected<'a>(text: &str, words: &'a [String]) -> Option<&'a str> {
    let low = text.to_lowercase();
    let first = low.lines().next().unwrap_or("");
    words.iter().find(|w| {
        let w = w.to_lowercase();
        first.contains(&w) || low.lines().any(|l| lead(l).starts_with(&w))
    }).map(String::as_str)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fate {
    /// a blank line, a heading, an index of an earlier move
    Frame,
    Keep(&'static str),
    /// old, and nobody said that it is done
    Ask,
    Move,
    /// decided when all parts are known: marked as done?
    Open(bool),
}

pub struct Part {
    pub first: usize,
    pub last: usize,
    pub text: String,
    pub fate: Fate,
    pub day: Option<Day>,
    /// what stands in the file instead of it
    pub index: String,
}

fn item(line: &str) -> bool {
    let rest = line.strip_prefix(['-', '*', '+']).or_else(|| when::number(line, 1, 3).and_then(|(_, r)| r.strip_prefix(['.', ')'])));
    rest.is_some_and(|r| r.starts_with(char::is_whitespace))
}

fn heading(line: &str) -> bool {
    let n = line.bytes().take_while(|c| *c == b'#').count();
    (1..=6).contains(&n) && line.get(n..).is_some_and(|r| r.starts_with(char::is_whitespace))
}

/// "PROGRESS: .." -> PROGRESS
fn key(line: &str) -> Option<&str> {
    let (k, _) = line.split_once(':')?;
    (k.starts_with(|c: char| c.is_ascii_uppercase()) && k.bytes().all(|c| c.is_ascii_uppercase() || c == b'_')).then_some(k)
}

/// (2026-12-31 10:00) or (12-31 10:00) at the beginning of an entry of a header line.
fn entry_day(entry: &str) -> Option<(Option<i64>, i64, i64)> {
    let t = entry.trim_start();
    let t = t.strip_prefix('(').unwrap_or(t).trim_start();
    let (year, t) = match when::number(t, 4, 4).and_then(|(y, r)| Some((y, r.strip_prefix('-')?))) {
        Some((y, r)) if (2000..2100).contains(&y) => (Some(y), r),
        _ => (None, t),
    };
    let (m, t) = when::number(t, 1, 2)?;
    let (d, t) = when::number(t.strip_prefix('-')?, 1, 2)?;
    let (_, t) = when::number(t.strip_prefix([' ', 'T'])?, 1, 2)?;
    when::number(t.strip_prefix(':')?, 1, 1)?;
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then_some((year, m, d))
}

/// A header line whose old states hang behind it, each after "Before:": the oldest of them can go.
fn chain(n: usize, line: &str, keep: usize, history: &str) -> Vec<Part> {
    let part = |text: &str, fate, index: String| Part { first: n, last: n, text: text.into(), fate, day: None, index };
    let whole = vec![part(line, Fate::Keep("檔頭"), String::new())];
    let content = line.trim_end_matches(['\r', '\n']);
    let starts: Vec<usize> = content.match_indices("Before:").map(|(at, _)| at).filter(|at| content.get(..*at).is_some_and(|b| b.ends_with(char::is_whitespace))).collect();
    let (Some(_), Some(&cut)) = (key(line), starts.get(keep)) else { return whole };
    let entries: Vec<&str> = starts.iter().zip(starts.iter().skip(1).chain([&content.len()])).filter_map(|(a, b)| content.get(a + "Before:".len()..*b)).collect();
    let head = content.get(key(line).map_or(0, str::len) + 1..starts.first().copied().unwrap_or(0)).unwrap_or("");
    let days: Vec<_> = [head].into_iter().chain(entries.iter().copied()).filter_map(entry_day).collect();
    let goes_up = days.iter().zip(days.iter().skip(1)).any(|(a, b)| if a.0.is_some() && b.0.is_some() { b > a } else { (b.1, b.2) > (a.1, a.2) });
    if goes_up || entries.iter().any(|e| e.trim().is_empty()) {
        return vec![part(line, Fate::Keep("檔頭：Before: 的先後看不出來，整行留著"), String::new())];
    }
    let (stay, go) = content.split_at(cut);
    let day = entries.get(keep).and_then(|e| entry_day(e)).map_or("?".into(), |(y, m, d)| format!("{}{m:02}-{d:02}", y.map_or(String::new(), |y| format!("{y}-"))));
    let index = format!("[RESUME_ARCHIVED: {} older entries | {day} | {history} | sha256={}]", starts.len() - keep, sha(go.as_bytes()).get(..16).unwrap_or(""));
    vec![part(stay, Fate::Keep("檔頭"), String::new()), part(go, Fate::Move, index), part(line.get(content.len()..).unwrap_or(""), Fate::Frame, String::new())]
}

/// Every part of TEXT and what becomes of it. DONE: lines somebody read and calls finished. The parts put together are TEXT again.
pub fn plan(text: &str, set: &Limits, history: &str, done: &[(usize, usize)]) -> Vec<Part> {
    let (mut parts, mut block, mut title, mut begun) = (Vec::new(), Vec::<(usize, &str)>::new(), "", false);
    let close = |parts: &mut Vec<Part>, block: &mut Vec<(usize, &str)>, title: &str, begun: &mut bool| {
        let lines = std::mem::take(block);
        if lines.is_empty() {
            return;
        }
        if !std::mem::replace(begun, true) {
            lines.iter().for_each(|(n, l)| parts.extend(chain(*n, l, set.keep, history)));
            return;
        }
        let whole = if lines.iter().any(|(_, l)| l.trim_start().starts_with("UPDATED:")) { Some("現況（有 UPDATED 那段）") } else { protected(title, &set.protect).map(|_| "受保護的標題") };
        let mut groups: Vec<Vec<(usize, &str)>> = Vec::new();
        for (n, l) in lines {
            match groups.last_mut() {
                Some(g) if whole.is_some() || !item(l) => g.push((n, l)),
                _ => groups.push(vec![(n, l)]),
            }
        }
        for g in groups {
            let (Some(&(first, top)), Some(&(last, _))) = (g.first(), g.last()) else { continue };
            let text: String = g.iter().map(|(_, l)| *l).collect();
            let day = day_in(&text);
            let marked = || if set.marks.is_empty() { says_done(top) || says_done(title) } else { set.marks.iter().any(|m| top.contains(m.as_str()) || title.contains(m.as_str())) };
            let fate = match whole {
                Some(why) => Fate::Keep(why),
                None if protected(&text, &set.protect).is_some() => Fate::Keep("有受保護的字"),
                None => Fate::Open(set.all_done || marked() || done.iter().any(|(a, b)| *a <= first && last <= *b)),
            };
            parts.push(Part { first, last, text, fate, day, index: String::new() });
        }
    };
    for (n, line) in text.split_inclusive('\n').enumerate() {
        let n = n + 1;
        if line.trim().is_empty() || heading(line) || line.starts_with(INDEX) {
            close(&mut parts, &mut block, title, &mut begun);
            if heading(line) {
                (title, begun) = (line.trim(), true); // a heading comes first: there is no header to keep
            }
            parts.push(Part { first: n, last: n, text: line.into(), fate: Fate::Frame, day: None, index: String::new() });
        } else {
            block.push((n, line));
        }
    }
    close(&mut parts, &mut block, title, &mut begun);
    let mut days: Vec<Day> = parts.iter().filter(|p| matches!(p.fate, Fate::Open(_))).filter_map(|p| p.day).collect();
    days.sort_unstable_by(|a, b| b.cmp(a));
    let cut = if days.len() > set.keep { days.get(set.keep.saturating_sub(1)).copied() } else { None };
    for p in &mut parts {
        let Fate::Open(finished) = p.fate else { continue };
        p.fate = match (cut, p.day) {
            (Some(cut), Some(day)) if day < cut => if finished { Fate::Move } else { Fate::Ask },
            (_, None) => Fate::Keep("沒有寫完整日期，看不出先後"),
            _ => Fate::Keep("最近的"),
        };
        if p.fate == Fate::Move {
            let words = lead(p.text.lines().next().unwrap_or("")).split_whitespace().collect::<Vec<_>>().join(" ").replace('|', "/");
            let words: String = words.trim().chars().take(60).collect();
            let end = if p.text.ends_with("\r\n") { "\r\n" } else if p.text.ends_with('\n') { "\n" } else { "" };
            let (y, m, d) = p.day.unwrap_or_default();
            p.index = format!("{INDEX} {} | {y:04}-{m:02}-{d:02} | {history} | sha256={}{end}", if words.is_empty() { "section" } else { &words }, sha(p.text.as_bytes()).get(..16).unwrap_or(""));
        }
    }
    parts
}

pub fn after(parts: &[Part]) -> String {
    parts.iter().map(|p| if p.fate == Fate::Move { p.index.as_str() } else { p.text.as_str() }).collect()
}

/// (bytes, longest line in bytes, lines)
fn size(text: &[u8]) -> (usize, usize, usize) {
    let lines: Vec<usize> = text.split(|c| *c == b'\n').map(|l| l.strip_suffix(b"\r").unwrap_or(l).len()).collect();
    (text.len(), lines.iter().copied().max().unwrap_or(0), lines.len() - usize::from(text.ends_with(b"\n") || text.is_empty()))
}

/// What a conversation reads before it begins: the files with the rules, and where the work stands.
fn at_start(at: &Place) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let inside = |folder: PathBuf, fits: &dyn Fn(&str) -> bool| -> Vec<PathBuf> {
        let mut all: Vec<PathBuf> = fs::read_dir(folder).into_iter().flatten().flatten().filter(|e| fits(&e.file_name().to_string_lossy())).map(|e| e.path()).filter(|p| p.is_file()).collect();
        all.sort();
        all
    };
    let rules = ["CLAUDE.md", "CLAUDE.local.md", "AGENTS.md"].map(|n| at.project.join(n)).into_iter().filter(|p| p.is_file()).chain(inside(at.project.join(".agent/rules"), &|n| n.ends_with(".md"))).collect();
    (rules, inside(at.director.clone(), &|n| n.starts_with("RESUME_STATE") && n.ends_with(".md")))
}

/// (every line of the table, what is too long)
pub fn sizes(at: &Place, set: &Limits) -> Result<(Vec<String>, Vec<String>), String> {
    let (rules, resumes) = at_start(at);
    let (mut rows, mut long, mut all) = (Vec::new(), Vec::new(), 0);
    let name = |p: &Path| p.strip_prefix(&at.project).unwrap_or(p).to_string_lossy().replace('\\', "/");
    for (path, rule) in rules.iter().map(|p| (p, true)).chain(resumes.iter().map(|p| (p, false))) {
        let bytes = read(path)?.unwrap_or_default();
        if std::str::from_utf8(&bytes).is_err() {
            long.push(format!("{} 不是 UTF-8 的文字檔，讀不了", name(path)));
            continue;
        }
        let (n, line, lines) = size(&bytes);
        if rule || path.file_name().is_some_and(|f| f == "RESUME_STATE.md") {
            all += n;
        }
        let wrong = if rule { (lines > RULE_LINES).then(|| format!("{lines} 行，上限 {RULE_LINES} 行")) } else if n > set.bytes { Some(format!("{n} 位元組，上限 {}", set.bytes)) } else {
            (line > set.line).then(|| format!("有一行 {line} 位元組，上限 {}", set.line))
        };
        rows.push(format!("{} {}：{n} 位元組、{lines} 行，最長一行 {line}", if wrong.is_some() { "太長" } else { "OK  " }, name(path)));
        long.extend(wrong.map(|w| format!("{} 太長（{w}）", name(path))));
    }
    rows.push(format!("{} 每次開場要讀的全部：{all} 位元組，上限 {ALL}", if all > ALL { "太長" } else { "OK  " }));
    if all > ALL {
        long.push(format!("每次開場要讀的檔加起來 {all} 位元組，上限 {ALL}"));
    }
    Ok((rows, long))
}

/// NEW in the place of WAS; when somebody else has written the file since, his words stay.
pub fn swap(file: &Path, was: &[u8], new: &[u8]) -> Result<(), String> {
    if read(file)?.as_deref() != Some(was) {
        return Err(format!("{} 剛剛被別人改了，沒有動它", file.display()));
    }
    put(file, new)
}

pub fn tidy(words: &Words) -> Result<(String, i32), String> {
    let at = place(Path::new(words.get("--project").unwrap_or(".")), words.get("--director").map(Path::new))?;
    let mut set = limits(&json(&at.director.join("director_work.json"))?.unwrap_or_default());
    if let Some(n) = words.get("--keep") {
        set.keep = n.parse().ok().filter(|n| *n > 0).ok_or("--keep 後面寫大於 0 的整數")?;
    }
    let done: Vec<(usize, usize)> = words.all("--done").iter().map(|w| {
        let (a, b) = w.split_once('-').unwrap_or((w, w));
        Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
    }).collect::<Option<_>>().ok_or("--done 後面寫行號，例如 14-16")?;
    let (mut out, long) = sizes(&at, &set)?;
    let file = words.get("--file").map_or_else(|| at.director.join("RESUME_STATE.md"), PathBuf::from);
    let Some(raw) = read(&file)? else {
        return if words.has("--file") { Err(format!("沒有 {} 這個檔", file.display())) } else { Ok((format!("{}\nDW_TIDY: 沒有 RESUME_STATE.md，沒有東西可搬", out.join("\n")), i32::from(!long.is_empty()))) };
    };
    let text = std::str::from_utf8(&raw).map_err(|_| format!("{} 不是 UTF-8 的文字檔，沒有動它", file.display()))?;
    let (now, ahead) = (when::now(), when::zone(&at.project).unwrap_or(0));
    let today = when::local(now, ahead);
    let history = format!("RESUME_HISTORY_{}.md", today.get(..10).unwrap_or("").replace('-', ""));
    let parts = plan(text, &set, &history, &done);
    let moved: Vec<&Part> = parts.iter().filter(|p| p.fate == Fate::Move).collect();
    let first = |p: &Part| p.text.lines().next().unwrap_or("").trim().chars().take(50).collect::<String>();
    out.extend(parts.iter().filter_map(|p| match p.fate {
        Fate::Move => Some(format!("會搬 第 {}-{} 行：{}", p.first, p.last, first(p))),
        Fate::Ask => Some(format!("要看 第 {}-{} 行，舊的、沒有標做完：{}（做完了就加 --done {}-{}）", p.first, p.last, first(p), p.first, p.last)),
        _ => None,
    }));
    let new = after(&parts);
    let left = size(new.as_bytes());
    if left.0 > set.bytes || left.1 > set.line {
        let mut keep: Vec<&Part> = parts.iter().filter(|p| matches!(p.fate, Fate::Keep(_) | Fate::Ask)).collect();
        keep.sort_by_key(|p| std::cmp::Reverse(p.text.len()));
        out.push(format!("搬完還是太長（{} 位元組，最長一行 {}），最大的幾段要你自己縮短：", left.0, left.1));
        out.extend(keep.iter().take(5).map(|p| format!("  第 {}-{} 行 {} 位元組：{}", p.first, p.last, p.text.len(), first(p))));
    }
    if moved.is_empty() || !words.has("--write") {
        let word = if moved.is_empty() { "沒有可以搬的".to_string() } else { format!("{} 段可以搬，還沒有動；加 --write 才搬", moved.len()) };
        out.push(format!("DW_TIDY: {word}｜現在 {} 位元組，搬完 {}", raw.len(), new.len()));
        return Ok((out.join("\n"), i32::from(!long.is_empty())));
    }
    let end = if new.contains("\r\n") { "\r\n" } else { "\n" };
    let source = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let book = file.with_file_name(&history);
    let had = read(&book)?;
    let mut more = had.clone().unwrap_or_else(|| format!("# {} - moved word for word from {source}; never edit, read when needed{end}{end}", history.trim_end_matches(".md")).into_bytes());
    for p in &moved {
        let close = if p.text.ends_with('\n') { "" } else { end };
        more.extend(format!("<!-- RESUME_ARCHIVE from={source} lines={}-{} at={today} sha256={} bytes={} -->{end}{}{close}<!-- /RESUME_ARCHIVE -->{end}", p.first, p.last, sha(p.text.as_bytes()), p.text.len(), p.text).into_bytes());
    }
    // first the copy, then the history, then the file: whoever is cut off in between has everything at least once
    let copy = file.with_file_name(format!("{source}.{}.bak", today.get(..16).unwrap_or("").replace(['-', ':'], "").replace('T', "-")));
    if !copy.exists() {
        put(&copy, &raw)?;
    }
    put(&book, &more)?;
    swap(&file, &raw, new.as_bytes()).map_err(|e| format!("{e}；再跑一次（{history} 裡多了一份，不影響）"))?;
    out.push(format!("DW_TIDY: OK 搬了 {} 段到 {history}，{} → {} 位元組｜原本的留在 {}", moved.len(), raw.len(), new.len(), copy.file_name().unwrap_or_default().to_string_lossy()));
    Ok((out.join("\n"), 0))
}
