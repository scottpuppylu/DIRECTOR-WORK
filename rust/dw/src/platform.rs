//! The four platforms: reads what each one sends into one form, and writes an answer in the form each one reads. It translates; it judges nothing.
use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Platform {
    Cld,
    Cdx,
    Agy,
    Dsh,
}
pub use Platform::{Agy, Cdx, Cld, Dsh};
pub const ALL: [Platform; 4] = [Cld, Cdx, Agy, Dsh];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Shell,
    Write,
    Other,
}

/// One event of any platform.
#[derive(Debug)]
pub struct Call {
    pub readable: bool,
    pub session: String,
    pub event: String,
    pub cwd: String,
    pub tool: String,
    pub input: Value,
    pub kind: Kind,
}

impl Call {
    /// The shell line, when it is one.
    pub fn line(&self) -> &str {
        let found = ["command", "cmd", "CommandLine"].iter().find_map(|k| self.input.get(k).and_then(Value::as_str));
        if self.kind == Kind::Shell { found.unwrap_or("") } else { "" }
    }
}

/// What the shell itself answers; what a check of 6.2.0 says goes out as it is.
pub enum Say {
    Stop(String),
    GoOn(Option<String>),
}

pub struct Out {
    pub code: i32,
    pub out: Vec<u8>,
    pub err: Vec<u8>,
}

fn text(v: &Value, keys: &[&str]) -> String {
    keys.iter().find_map(|k| v.get(k).and_then(Value::as_str)).unwrap_or("").to_string()
}

fn kind_of(tool: &str) -> Kind {
    match tool {
        "Bash" | "PowerShell" | "exec_command" | "shell_command" | "run_command" | "bash" | "powershell" => Kind::Shell,
        "Write" | "Edit" | "MultiEdit" | "NotebookEdit" | "apply_patch" | "write_to_file" | "write_file" | "edit_file"
        | "replace_file_content" | "multi_replace_file_content" => Kind::Write,
        _ => Kind::Other,
    }
}

/// JSON as the platforms send it: a byte order mark in front is read over.
pub fn parse(raw: &[u8]) -> Option<Value> {
    serde_json::from_slice(raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw)).ok()
}

impl Platform {
    pub fn of(name: &str) -> Option<Platform> {
        ALL.into_iter().find(|p| p.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Cld => "cld",
            Cdx => "cdx",
            Agy => "agy",
            Dsh => "dsh",
        }
    }

    /// MORE: what stands behind `--`. DSH sends no JSON: dsh_guard.py gets the line as --command, git's pre-push the remote.
    pub fn read(self, raw: &[u8], more: &[String]) -> Call {
        if self == Dsh {
            let at = more.iter().position(|w| w == "--command");
            let line = match at {
                Some(at) => more.get(at + 1).cloned().unwrap_or_default(),
                None => format!("git push {}", more.first().map(String::as_str).unwrap_or("")),
            };
            return Call {
                readable: true,
                session: std::env::var("DSH_SESSION_ID").or_else(|_| std::env::var("DW_SESSION_ID")).unwrap_or_default(),
                event: String::new(),
                cwd: String::new(),
                tool: "Bash".into(),
                input: json!({ "command": line }),
                kind: Kind::Shell,
            };
        }
        let given = parse(raw).filter(Value::is_object);
        let v = given.as_ref().unwrap_or(&Value::Null);
        let (tool, input) = match v.get("toolCall") {
            Some(call) => (text(call, &["name"]), ["args", "arguments", "input"].iter().find_map(|k| call.get(k))),
            None => (text(v, &["tool_name"]), v.get("tool_input")),
        };
        let mut input = input.cloned().unwrap_or(Value::Null);
        if let Some(inner) = input.as_str().and_then(|s| parse(s.as_bytes())) {
            input = inner; // Antigravity has sent the arguments as a text too
        }
        Call {
            readable: !tool.is_empty(),
            session: text(v, &["session_id", "conversationId"]),
            event: text(v, &["hook_event_name", "hookEventName"]),
            cwd: text(v, &["cwd"]),
            kind: kind_of(&tool),
            tool,
            input,
        }
    }

    /// Did the program do its work? Only the exit codes this platform's checks answer with count; a crash is no answer.
    pub fn is_answer(self, gate: bool, done: &Out) -> bool {
        let said = |what: &str| String::from_utf8_lossy(&done.err).contains(what);
        match (self, done.code) {
            (Agy, 0) if gate => {
                let out = String::from_utf8_lossy(&done.out);
                let last = out.trim().lines().last().and_then(|l| parse(l.as_bytes()));
                last.is_some_and(|v| v.get("decision").is_some_and(Value::is_string))
            }
            (_, 0) => true,
            (Dsh, 1) => !said("Traceback (most recent call last)"),
            // Python ends with 2 as well when the file it should run is not there
            (Cld | Cdx | Dsh, 2) => !said("can't open file"),
            _ => false,
        }
    }

    pub fn answer(self, gate: bool, call: &Call, say: Say) -> Out {
        let out = |code, out: String, err: String| Out { code, out: out.into_bytes(), err: err.into_bytes() };
        let line = |v: Value| format!("{v}\n");
        match (self, say) {
            (Agy, Say::Stop(t)) if gate => out(0, line(json!({"decision": "deny", "reason": t})), String::new()),
            (Agy, Say::GoOn(None)) if gate => out(0, line(json!({"decision": "allow"})), String::new()),
            (Agy, Say::GoOn(Some(t))) if gate => out(0, line(json!({"decision": "allow", "reason": t})), String::new()),
            (Agy, _) => out(0, line(if call.event == "Stop" { json!({"decision": "allow"}) } else { json!({}) }), String::new()),
            (Dsh, Say::Stop(t)) => out(2, String::new(), t + "\n"),
            (Dsh, Say::GoOn(None)) => out(0, String::new(), String::new()),
            (Dsh, Say::GoOn(Some(t))) => out(1, t + "\n", String::new()), // 1: a reminder, read it and decide
            (Cld | Cdx, Say::Stop(t)) if gate => out(2, String::new(), t + "\n"),
            (Cld | Cdx, Say::GoOn(Some(t))) if gate => {
                let more = json!({"hookEventName": "PreToolUse", "additionalContext": t});
                out(0, line(json!({"systemMessage": t, "hookSpecificOutput": more})), String::new())
            }
            (Cld | Cdx, Say::GoOn(None)) => out(0, String::new(), String::new()),
            // what the user says, the end, the start, after an action: never stopped by an error of DW
            (Cld | Cdx, Say::Stop(t) | Say::GoOn(Some(t))) => out(0, line(json!({"systemMessage": t})), String::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_form_for_all() {
        let c = Cld.read(br#"{"session_id":"s","hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"ls"}}"#, &[]);
        assert_eq!((c.session.as_str(), c.line(), c.kind, c.readable), ("s", "ls", Kind::Shell, true));
        let a = Agy.read(br#"{"conversationId":"s","hookEventName":"PreToolUse","toolCall":{"name":"run_command","args":{"CommandLine":"ls"}}}"#, &[]);
        assert_eq!((a.session.as_str(), a.line(), a.kind), ("s", "ls", Kind::Shell));
        let a = Agy.read(br#"{"toolCall":{"name":"run_command","args":"{\"CommandLine\":\"ls\"}"}}"#, &[]);
        assert_eq!(a.line(), "ls");
        assert_eq!(Dsh.read(b"", &["--command".into(), "ls".into()]).line(), "ls");
        assert_eq!(Dsh.read(b"", &["origin".into(), "url".into()]).line(), "git push origin");
        assert!(!Cld.read(b"{", &[]).readable);
        assert!(!Cld.read(b"[1]", &[]).readable);
        assert_eq!(Cld.read(b"\xef\xbb\xbf{\"tool_name\":\"Read\"}", &[]).tool, "Read");
    }

    #[test]
    fn a_crash_is_no_answer() {
        let o = |code, out: &str, err: &str| Out { code, out: out.into(), err: err.into() };
        assert!(Cld.is_answer(true, &o(2, "", "BLOCKED")));
        assert!(!Cld.is_answer(true, &o(2, "", "python: can't open file 'x'")));
        assert!(!Cld.is_answer(true, &o(1, "", "Traceback (most recent call last)")));
        assert!(!Agy.is_answer(true, &o(0, "", "")));
        assert!(Agy.is_answer(true, &o(0, "{\"decision\":\"allow\"}\n", "")));
        assert!(Dsh.is_answer(true, &o(1, "a reminder", "")));
        assert!(!Dsh.is_answer(true, &o(1, "", "Traceback (most recent call last):")));
    }
}
