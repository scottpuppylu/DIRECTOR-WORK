//! dwtry dump RULES OUT                 compile every rule -> the same text as check/reference.py writes
//! dwtry pack RULES OUT                 compile every rule once and keep the words in one file (what a release ships)
//! dwtry answer RULES CASES OUT STEPS   every question (rule number, text): search, match, fullmatch with all groups
//! dwtry judge PACK                     one hook call: JSON on stdin, every rule of PACK searched in its command
//! dwtry append FILE WRITER LINES PAD START_MS   add lines to a shared file, each with one write
//! dwtry slow RULES STEPS               rules that explode: how long until the step limit stops them
//! RULES: one JSON list per line [flags, "s" or "b", pattern]. CASES: [rule number, text].
use recompile::{BUDGET, Program, compile_raw, from_codes};
use serde_json::Value;
use sre_engine::{Request, State, StrDrive, engine::Fuel};
use std::fmt::Write as _;
use std::io::{Read as _, Write as _};
use std::time::Instant;

type Rule = (u32, bool, Vec<u32>);

fn rules(path: &str) -> Vec<Rule> {
    let text = std::fs::read_to_string(path).expect("rules file");
    text.lines()
        .map(|l| {
            let v: Value = serde_json::from_str(l).expect("rule line");
            // a pattern with a lone surrogate comes as a list of numbers: JSON text cannot hold it here
            let p = match &v[2] {
                Value::String(s) => s.chars().map(u32::from).collect(),
                other => other.as_array().unwrap().iter().map(|n| n.as_u64().unwrap() as u32).collect(),
            };
            (v[0].as_u64().unwrap() as u32, v[1] == "s", p)
        })
        .collect()
}

fn compile(r: &Rule) -> Result<Program, String> {
    std::panic::catch_unwind(|| compile_raw(&from_codes(r.2.iter().copied()), r.0, r.1, BUDGET)).unwrap_or_else(|_| Err("PANIC".into()))
}

fn show(r: &Result<Program, String>) -> String {
    let mut s = String::new();
    match r {
        Err(e) => {
            s.push_str("ERR ");
            for c in e.chars() {
                if c == ' ' || c.is_ascii_graphic() { s.push(c) } else { write!(s, "<{:x}>", c as u32).unwrap() }
            }
        }
        Ok(p) => {
            write!(s, "OK {} {} ", p.flags, p.groups).unwrap();
            for (n, g) in &p.names {
                for c in n.chars() { write!(s, "{:x}.", c as u32).unwrap() }
                write!(s, "={g},").unwrap();
            }
            s.push('|');
            for w in &p.code { write!(s, " {w}").unwrap() }
        }
    }
    s
}

/// None: the step limit was reached, so there is no answer. Steps used come back too.
fn ask<S: StrDrive>(text: S, end: usize, code: &[u32], groups: usize, how: u8, steps: u64) -> (Option<Option<Vec<i64>>>, u64) {
    let rq = Request::new(text, 0, end, code, how == 2);
    let mut st = State::default();
    st.fuel = Fuel(steps);
    let hit = if how == 0 { st.search(rq) } else { st.py_match(&rq) };
    let used = steps - st.fuel.0;
    if st.stopped { return (None, used) }
    if !hit { return (Some(None), used) }
    let mut v = vec![st.start as i64, st.cursor.position as i64];
    for k in 0..groups {
        let (a, b) = st.marks.get(k);
        if a.is_some() && b.is_some() { v.extend([a.unpack() as i64, b.unpack() as i64]) } else { v.extend([-1, -1]) }
    }
    (Some(Some(v)), used)
}

fn answer(r: &str, c: &str, out: &str, steps: u64) {
    let compiled: Vec<(bool, Option<Program>)> = rules(r).iter().map(|r| (r.1, compile(r).ok())).collect();
    let (mut o, mut most, mut stopped, mut n) = (String::new(), (0, 0), 0, 0);
    for (line, l) in std::fs::read_to_string(c).expect("cases file").lines().enumerate() {
        let v: Value = serde_json::from_str(l).unwrap();
        let (text, t) = (&compiled[v[0].as_u64().unwrap() as usize], v[1].as_str().unwrap());
        let Some(p) = &text.1 else { o.push_str("no rule\n"); continue };
        let mut bytes: Vec<u8> = if text.0 { vec![] } else { t.chars().map(|c| c as u8).collect() };
        let len = bytes.len();
        bytes.push(0); // the engine looks at the byte after the last one it takes
        for how in 0..3u8 {
            let g = p.groups as usize;
            let (a, used) = if text.0 { ask(t, usize::MAX, &p.code, g, how, steps) } else { ask(&bytes[..], len, &p.code, g, how, steps) };
            n += 1;
            most = most.max((used, line));
            match a {
                None => { stopped += 1; o.push_str("STOPPED;") }
                Some(None) => o.push_str("-;"),
                Some(Some(s)) => { for x in s { write!(o, "{x},").unwrap() } o.push(';') }
            }
        }
        o.push('\n');
    }
    std::fs::write(out, o).unwrap();
    println!("questions {n} stopped by the limit {stopped} most steps {} (case {})", most.0, most.1 + 1);
}

fn pack(r: &str, out: &str) {
    let all: Vec<Program> = rules(r).iter().filter(|r| r.1).filter_map(|r| compile(r).ok()).collect();
    let (mut head, mut body) = (vec![0x4457_3031, all.len() as u32], vec![]);
    for p in &all { head.extend([body.len() as u32, p.code.len() as u32]); body.extend(&p.code) }
    let bytes: Vec<u8> = head.iter().chain(&body).flat_map(|w| w.to_le_bytes()).collect();
    std::fs::write(out, bytes).unwrap();
}

fn judge(p: &str) -> i32 {
    let mut input = vec![];
    std::io::stdin().lock().read_to_end(&mut input).unwrap();
    let call: Value = serde_json::from_slice(&input).unwrap();
    let line = call["tool_input"]["command"].as_str().unwrap_or("");
    let w: Vec<u32> = std::fs::read(p).unwrap().chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
    let n = w[1] as usize;
    let (mut hits, mut steps) = (0, 20_000_000);
    for i in 0..n {
        let o = 2 + 2 * n + w[2 + 2 * i] as usize;
        let (a, used) = ask(line, usize::MAX, &w[o..o + w[3 + 2 * i] as usize], 0, 0, steps);
        steps -= used.min(steps);
        match a { None => return 2, Some(Some(_)) => hits += 1, Some(None) => {} }
    }
    println!("{hits}");
    0
}

fn append(a: &[String]) {
    let (n, pad, at): (u32, usize, u128) = (a[2].parse().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap());
    let fill = "x".repeat(pad);
    while std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() < at { std::thread::sleep(std::time::Duration::from_millis(1)) }
    for i in 0..n {
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&a[0]).expect("open");
        let s = format!("{{\"w\":{},\"i\":{i},\"p\":\"{fill}\"}}\n", a[1]);
        assert_eq!(f.write(s.as_bytes()).expect("write"), s.len());
    }
}

/// Each line: [flags, "s", pattern, text]
fn slow(r: &str, steps: u64) -> i32 {
    let mut bad = 0;
    for l in std::fs::read_to_string(r).unwrap().lines() {
        let v: Value = serde_json::from_str(l).unwrap();
        let (p, t) = (v[2].as_str().unwrap(), v[3].as_str().unwrap());
        let code = compile(&(v[0].as_u64().unwrap() as u32, true, p.chars().map(u32::from).collect())).unwrap();
        let t0 = Instant::now();
        let (a, used) = ask(t, usize::MAX, &code.code, 0, 0, steps);
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        bad += (a.is_some() || ms > 200.0) as i32;
        println!("{} {ms:8.1} ms  {used:>10} steps  {p}", if a.is_none() { "stopped " } else { "FINISHED" });
    }
    bad
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    // a deep rule needs more stack than the 1 MB a Windows main thread has
    let big = |f: Box<dyn FnOnce() + Send>| std::thread::Builder::new().stack_size(16 << 20).spawn(f).unwrap().join().unwrap();
    match a.first().map(String::as_str) {
        Some("dump") => { let (i, o) = (a[1].clone(), a[2].clone()); big(Box::new(move || { let mut s = String::new(); for r in rules(&i) { s.push_str(&show(&compile(&r))); s.push('\n') } std::fs::write(o, s).unwrap() })) }
        Some("pack") => pack(&a[1], &a[2]),
        Some("answer") => { let a = a.clone(); big(Box::new(move || answer(&a[1], &a[2], &a[3], a[4].parse().unwrap()))) }
        Some("judge") => std::process::exit(judge(&a[1])),
        Some("append") => append(&a[1..]),
        Some("slow") => std::process::exit(slow(&a[1], a[2].parse().unwrap())),
        _ => println!("rules are compiled as CPython {} does", recompile::PYTHON),
    }
}
