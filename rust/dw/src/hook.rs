//! One event of a platform. The checks are still the Python of 6.2.0: dw starts them, and what they say goes out byte for byte.
//! When they cannot answer: the version before; then the short list. Nobody is told "checked" when nobody checked.
use crate::platform::{Call, Kind, Out, Platform, Say};
use crate::{Args, facts, guard, rules, say, store, wire};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Before an action: nobody waits longer than this for a check that hangs.
const GATE: Duration = Duration::from_secs(3);
/// On a machine with nothing left to give the limit is met by checks that are in order, and a test of something else would fail: a debug build takes
/// the limit from DW_TEST_GATE_MS. A release build knows no such word.
fn gate_limit() -> Duration {
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var("DW_TEST_GATE_MS").ok().and_then(|ms| ms.parse().ok()) {
        return Duration::from_millis(ms);
    }
    GATE
}
/// Every other moment has the limit 6.2.0 has: the platform ends it after 60 seconds.
const OTHER: Duration = Duration::from_secs(55);
/// The exit code for "this version has no answer"; the starter and another dw go on to the next one.
const NO_ANSWER: i32 = 70;

/// Why nobody checked: a short name for the record, and the sentence.
#[derive(Clone, Debug)]
pub struct Why(pub &'static str, pub String);

struct Event<'a> {
    platform: Platform,
    gate: bool,
    check: &'a str,
    more: &'a [String],
    dw: PathBuf,
    me: String,
    end: Instant,
}

/// Runs F in a thread of its own and waits for it no longer than END.
fn within<T: Send + 'static>(end: Instant, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || tx.send(f()));
    rx.recv_timeout(end.saturating_duration_since(Instant::now())).ok()
}

/// NAME as it stands when it is a file; else the first Python on the PATH. Never one in the folder the action runs in.
pub fn find_python(name: &str) -> Option<PathBuf> {
    let given = Path::new(name);
    if given.is_absolute() && given.is_file() {
        return Some(given.into());
    }
    let folders: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH")?).filter(|p| p.is_absolute()).collect();
    let plain = (given.components().count() == 1).then_some(name);
    plain.into_iter().chain(["python3", "python", "py"]).find_map(|name| {
        let names = if cfg!(windows) && !name.ends_with(".exe") { format!("{name}.exe") } else { name.to_string() };
        // WindowsApps holds a python.exe of no size that only opens the shop
        folders.iter().map(|f| f.join(&names)).find(|p| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0))
    })
}

/// Starts ARGV, hands it RAW, and takes everything it says. Over the time it is ended.
fn start(program: &Path, argv: &[String], raw: &[u8], end: Instant) -> Result<Out, Why> {
    let broken = |e: std::io::Error| Why("DOES_NOT_START", format!("{} 開不起來（{e}）", program.display()));
    let mut child = Command::new(program).args(argv).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(broken)?;
    let (stdin, raw) = (child.stdin.take(), raw.to_vec());
    std::thread::spawn(move || stdin.map(|mut i| i.write_all(&raw))); // it may stop reading early: no error of ours
    let (mut stdout, mut stderr) = (child.stdout.take(), child.stderr.take());
    let (tx, rx) = mpsc::channel();
    let other = tx.clone();
    std::thread::spawn(move || {
        let mut all = Vec::new();
        let _ = stdout.as_mut().map(|s| s.read_to_end(&mut all));
        tx.send((true, all))
    });
    std::thread::spawn(move || {
        let mut all = Vec::new();
        let _ = stderr.as_mut().map(|s| s.read_to_end(&mut all));
        other.send((false, all))
    });
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut late = false;
    for _ in 0..2 {
        match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok((true, all)) => out = all,
            Ok((false, all)) => err = all,
            Err(_) => late = true,
        }
    }
    while !late {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(Out { code: status.code().unwrap_or(-1), out, err }),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(1)),
            _ => late = true,
        }
    }
    let _ = child.kill();
    Err(Why("TOO_SLOW", "檢查在時限內沒有做完（電腦忙的話，照原樣再做一次就好）".into()))
}

impl Event<'_> {
    /// The checks of one version. This one: its Python. Another one: its own dw answers.
    fn ask(&self, version: &str, raw: &[u8]) -> Result<Out, Why> {
        let home = store::home(&self.dw, version);
        let list = store::listing(&home).ok_or_else(|| Why("DAMAGED", format!("{version} 的檔案清單不見或壞了")))?;
        if let Some(name) = store::missing(&home, &list) {
            return Err(Why("DAMAGED", format!("{version} 少了或壞了 {name}")));
        }
        let done = if version == self.me {
            let check = wire::check(&self.dw, self.platform, self.check).map_err(|e| Why("NO_LIST", e))?;
            let fill = |w: &String| {
                let at = home.to_string_lossy().replace('\\', "/");
                w.replace("{tools}", &format!("{at}/tools")).replace("{adapters}", &format!("{at}/adapters"))
            };
            let mut argv: Vec<String> = check.iter().map(fill).collect();
            argv.extend(self.more.iter().cloned());
            let (name, argv) = argv.split_first().ok_or_else(|| Why("NO_LIST", "檢查指令是空的".into()))?;
            let python = find_python(name).ok_or_else(|| Why("NO_PYTHON", "找不到 Python，這一版的檢查要用它".into()))?;
            start(&python, argv, raw, self.end)?
        } else {
            let left = self.end.saturating_duration_since(Instant::now()).saturating_sub(Duration::from_millis(150));
            let mut argv: Vec<String> = ["hook", "--platform", self.platform.name(), "--kind", if self.gate { "gate" } else { "other" }, "--check", self.check, "--for", version, "--left", &left.as_millis().to_string(), "--"]
                .into_iter().map(str::to_string).collect();
            argv.extend(self.more.iter().cloned());
            start(&home.join(store::EXE), &argv, raw, self.end)?
        };
        if self.platform.is_answer(self.gate, &done) {
            return Ok(done);
        }
        let last = String::from_utf8_lossy(&done.err).trim().lines().last().unwrap_or("").chars().take(160).collect::<String>();
        Err(Why("CRASHED", format!("{version} 的檢查當掉了（結束碼 {}：{last}）", done.code)))
    }

    /// Nobody could check: the worst is stopped, the rest goes on, said once in a conversation and written down.
    fn unchecked(&self, call: &Call, why: &Why) -> Out {
        let stop = self.gate && guard::worst(call);
        facts::not_checked(&self.dw, self.platform.name(), self.check, why.0, stop);
        let repair = std::fs::read_to_string(self.dw.join("repair.txt")).unwrap_or_default();
        let repair = if repair.trim().is_empty() { "dw doctor --repair".to_string() } else { repair.trim().lines().collect::<Vec<_>>().join("；跑不起來就換這一行：") };
        let way = if why.0 == "TOO_SLOW" { String::new() } else { format!("修：由總監跑 {repair}") };
        let text = if stop {
            format!("[NOT_CHECKED] 還沒執行，也還沒有檢查：{}。推送、刪除、丟掉改動、碰密碼檔、改 DW 自己的檔，沒有檢查就先停，這不是不准。讀檔、改程式、git add、git commit 照常。{way}", why.1)
        } else {
            format!("[NOT_CHECKED] 這次沒有檢查：{}。一般工作照常做，這段期間沒有人查，回報時要寫明；推送、刪除、丟掉改動、密碼檔會先停。{way}", why.1)
        };
        if stop {
            return self.platform.answer(self.gate, call, Say::Stop(text));
        }
        let first = say::first(&self.dw, &call.session, why.0);
        self.platform.answer(self.gate, call, Say::GoOn(first.then_some(text)))
    }

    fn answer(&self, raw: &[u8], only: Option<&str>) -> Out {
        let call = self.platform.read(raw, self.more);
        if let Some(version) = only {
            return self.ask(version, raw).unwrap_or_else(|why| Out { code: NO_ANSWER, out: Vec::new(), err: why.1.into_bytes() });
        }
        if self.gate && call.kind != Kind::Other {
            if guard::repairs(&call, &self.dw) {
                return self.platform.answer(true, &call, Say::GoOn(None));
            }
            if let Some(text) = guard::own(&call, &self.dw) {
                return self.platform.answer(true, &call, Say::Stop(text));
            }
        }
        let rules::Opinion::NotBuilt = rules::look(&call); // block 5: until then only the checks below judge
        let mut versions = Vec::new();
        let mut first = None;
        match store::pointer(&self.dw) {
            Ok(now) => {
                for v in [Some(store::version_for(&self.dw, &call.session, &now)), Some(now.version), now.before].into_iter().flatten() {
                    if !versions.contains(&v) {
                        versions.push(v);
                    }
                }
            }
            Err(why) => first = Some(Why("NO_POINTER", why.into())),
        }
        for version in versions {
            match self.ask(&version, raw) {
                Ok(done) => return self.with_news(&call, done, first.as_ref()),
                Err(why) => {
                    let over = why.0 == "TOO_SLOW";
                    first.get_or_insert(why);
                    if over {
                        break;
                    }
                }
            }
        }
        let why = first.unwrap_or_else(|| Why("NO_VERSION", "沒有可以用的版本".into()));
        self.unchecked(&call, &why)
    }

    /// An answer that says nothing itself can carry ours: it works again, or the version before did the work.
    fn with_news(&self, call: &Call, done: Out, why: Option<&Why>) -> Out {
        let room = self.gate && done.code == 0 && done.out.is_empty() && done.err.is_empty() && matches!(self.platform, Platform::Cld | Platform::Cdx);
        if !room {
            return done;
        }
        let news = match why {
            Some(w) if say::first(&self.dw, &call.session, "BEFORE") => Some(format!("DW：{}，這次由另一版檢查，照常做。修：由總監跑 dw doctor --repair", w.1)),
            Some(_) => None,
            None => say::works_again(&self.dw),
        };
        if news.is_some() { self.platform.answer(true, call, Say::GoOn(news)) } else { done }
    }
}

pub fn main(args: &Args) -> i32 {
    std::panic::set_hook(Box::new(|_| {}));
    let begun = Instant::now();
    let Some(platform) = args.get("--platform").and_then(Platform::of) else {
        eprintln!("DW: --platform cld|cdx|agy|dsh");
        return 64;
    };
    let gate = args.get("--kind") != Some("other"); // a word nobody knows is the careful one
    let limit = args.get("--left").and_then(|ms| ms.parse().ok()).map(Duration::from_millis).unwrap_or(if gate { gate_limit() } else { OTHER });
    let end = begun + limit;
    // dw lives in DIRECTOR/dw/versions/<version>/
    let exe = std::env::current_exe().unwrap_or_default();
    let (home, dw) = (exe.parent(), exe.ancestors().nth(3));
    let (Some(me), Some(dw)) = (home.and_then(Path::file_name), dw) else { return NO_ANSWER };
    let event = Event { platform, gate, check: args.get("--check").unwrap_or(""), more: &args.more, dw: dw.to_path_buf(), me: me.to_string_lossy().into_owned(), end };
    // dsh_guard.py gets its line as a word; its stdin is the one of the shell and may never end
    let raw = if args.more.iter().any(|w| w == "--command") {
        Some(Vec::new())
    } else {
        within(end, || {
            let mut all = Vec::new();
            let _ = std::io::stdin().lock().read_to_end(&mut all);
            all
        })
    };
    let raw = raw.unwrap_or_default();
    let only = args.get("--for");
    let done = std::panic::catch_unwind(|| event.answer(&raw, only))
        .or_else(|_| std::panic::catch_unwind(|| event.unchecked(&platform.read(&raw, &args.more), &Why("CRASHED", "dw 自己當掉了".into()))));
    let Ok(done) = done else { return NO_ANSWER };
    let _ = std::io::stderr().lock().write_all(&done.err);
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(&done.out).and_then(|()| out.flush());
    done.code
}
