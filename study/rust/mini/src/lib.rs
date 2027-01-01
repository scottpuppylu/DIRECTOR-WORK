//! Study E26: one event of Claude Code in, the answer out, one line in a file. The judging is block 5 (guard), unchanged.
use guard::check::Guard;
use guard::rule::Profile;
use kit::{Action, Check, Fact, Facts, Got, Kind, Moment, Platform, Verdict, Weight};
use serde_json::{Value, json};

struct Nowhere;
impl Facts for Nowhere {
    fn add(&self, _: &str, _: &str, _: &str, _: &str, _: Value) -> Result<String, String> { Ok(String::new()) }
    fn since(&self, _: &str, _: &str) -> Got<Vec<Fact>> { Got::Nothing }
    fn latest(&self, _: &str, _: &str) -> Got<Option<Fact>> { Got::Nothing }
    fn every(&self, _: &str) -> Got<Vec<Fact>> { Got::Nothing }
}

fn append(path: &str, line: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    return guard::host::fs::append(path, line.as_bytes()).is_ok();
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::io::Write as _;
        std::fs::OpenOptions::new().append(true).create(true).open(path).and_then(|mut f| f.write_all(line.as_bytes())).is_ok()
    }
}

/// The exit code, then what goes to the one who asked.
pub fn judge(guard: &Guard, text: &str, record: &str) -> (i32, String) {
    let Ok(call) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else { return (2, "[NOT_CHECKED] the action could not be read\n".into()) };
    let (tool, input) = (call["tool_name"].as_str().unwrap_or(""), &call["tool_input"]);
    let shell = match tool { "Bash" => "bash", "PowerShell" => "powershell", _ => "" };
    let kind = match tool { "Bash" | "PowerShell" => Kind::Shell, "Write" | "Edit" => Kind::Write, "Read" => Kind::Read, _ => Kind::Other };
    let cwd = call["cwd"].as_str().unwrap_or(".");
    let action = Action {
        platform: Platform::Cld, moment: Moment::Before, session: call["session_id"].as_str().unwrap_or("").into(), agent: String::new(), tool: tool.into(), kind, shell: shell.into(),
        line: input["command"].as_str().unwrap_or("").into(), files: input["file_path"].as_str().map(str::to_owned).into_iter().collect(), cwd: cwd.into(), project: Some(cwd.into()),
        raw: json!({"tool_input": input}),
    };
    let (stop, names) = match guard.look(&action, &Nowhere) {
        Verdict::Clear => (false, String::new()),
        Verdict::NotChecked { why, .. } => (true, format!("NOT_CHECKED {why}")),
        Verdict::Found(f) => (f.iter().map(|f| f.weight).max() >= Some(Weight::Ask), f.iter().map(|f| format!("{} {}", f.rule, f.code)).collect::<Vec<_>>().join(", ")),
    };
    if !record.is_empty() && !append(record, &format!("{}\n", json!({"tool": tool, "stop": stop, "names": names}))) {
        return (2, "[NOT_CHECKED] the record could not be written\n".into());
    }
    if stop { (2, format!("BLOCKED [{names}]\n")) } else { (0, String::new()) }
}

pub fn ready() -> Guard {
    Guard::new(Profile::Worker, &[])
}

#[cfg(target_arch = "wasm32")]
mod door {
    use std::cell::RefCell;
    thread_local! {
        static GUARD: guard::check::Guard = super::ready();
        static OUT: RefCell<String> = RefCell::default();
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn room(n: usize) -> *mut u8 {
        let mut v = vec![0u8; n];
        let p = v.as_mut_ptr();
        std::mem::forget(v);
        p
    }
    /// `text` and `record` were made with `room`. Gives the exit code; the words are at `said`, `said_len` long.
    #[unsafe(no_mangle)]
    pub extern "C" fn judge(t: *mut u8, tn: usize, r: *mut u8, rn: usize) -> i32 {
        // SAFETY: both came from `room` with these lengths
        let (text, record) = unsafe { (Vec::from_raw_parts(t, tn, tn), Vec::from_raw_parts(r, rn, rn)) };
        let (code, words) = GUARD.with(|g| super::judge(g, &String::from_utf8_lossy(&text), &String::from_utf8_lossy(&record)));
        OUT.set(words);
        code
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn said() -> *const u8 { OUT.with_borrow(|o| o.as_ptr()) }
    #[unsafe(no_mangle)]
    pub extern "C" fn said_len() -> usize { OUT.with_borrow(String::len) }
}
