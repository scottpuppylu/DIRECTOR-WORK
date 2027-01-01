//! dw-pack: our own tool, never part of a pack. Called by .github/workflows/pack.yml on every push to the release branch, and by the person who releases.
mod git;
mod make;
mod ready;

use git::Repo;
use std::path::PathBuf;
use std::time::Instant;

const EDITIONS: &str = include_str!("../data/editions.json");
const HELP: &str = "dw-pack make --edition base|cld|cdx|agy|dsh --version V --system windows-x64|mac-arm64|linux-x64 --out DIR --program NAME=FILE [--program ..] [--repo DIR] [--also DIR] [--rev COMMIT]
                                            the pack of an edition, as a folder and as one .tar.gz; --also: the repository that has the adapters
dw-pack ready --edition E --version V [--repo DIR]   what one second can tell before a release: name, GitHub, day, number, tag
dw-pack next --edition E [--repo DIR]                the next version of an edition
dw-pack once --name N [--repo DIR] -- WORDS          runs WORDS; not again when they passed on this very commit
  exit codes: 0 done, 1 not done, 64 wrong words; once: the one of WORDS";

pub struct Edition {
    pub id: &'static str,
    pub mark: String,
    /// its line of editions.json: it goes into the pack, and dw install reads the platform there
    pub row: serde_json::Value,
}

pub fn edition(name: &str) -> Option<Edition> {
    let id = ["base", "cld", "cdx", "agy", "dsh"].into_iter().find(|e| *e == name)?;
    let mut row = serde_json::from_str::<serde_json::Value>(EDITIONS).ok()?.get(id)?.clone();
    row.as_object_mut()?.insert("id".into(), id.into());
    Some(Edition { id, mark: row.get("mark")?.as_str()?.to_string(), row })
}

struct Words(Vec<String>);

impl Words {
    fn all(&self, name: &str) -> Vec<&str> {
        self.0.iter().zip(self.0.iter().skip(1)).filter(|(w, _)| *w == name).map(|(_, v)| v.as_str()).collect()
    }
    fn need(&self, name: &str) -> Result<&str, String> {
        self.all(name).first().copied().ok_or_else(|| format!("{name} is missing"))
    }
}

fn run(name: &str, words: &Words, more: &[String]) -> Result<(String, i32), String> {
    let begun = Instant::now();
    let repo = Repo::of(&PathBuf::from(words.need("--repo").unwrap_or(".")));
    let of = || edition(words.need("--edition")?).ok_or_else(|| "--edition base|cld|cdx|agy|dsh".to_string());
    match name {
        "make" => {
            let (edition, version) = (of()?, words.need("--version")?);
            let repos: Vec<PathBuf> = [repo.0].into_iter().chain(words.all("--also").into_iter().map(PathBuf::from)).collect();
            let mut programs = Vec::new();
            for one in words.all("--program") {
                let (name, file) = one.split_once('=').ok_or("--program NAME=FILE")?;
                programs.push((name.to_string(), std::fs::read(file).map_err(|e| format!("{file}: {e}"))?));
            }
            if !programs.iter().any(|(n, _)| n == "dw" || n == "dw.exe") {
                return Err("--program dw=FILE is missing: a pack without dw does nothing".into());
            }
            let pack = make::pack(&edition, version, &repos, words.need("--rev").unwrap_or("HEAD"), &programs)?;
            let system = words.need("--system")?;
            if !["windows-x64", "mac-arm64", "linux-x64"].contains(&system) {
                return Err(format!("--system windows-x64|mac-arm64|linux-x64, not {system}"));
            }
            let out = PathBuf::from(words.need("--out")?);
            let (file, sha) = make::write(&out, &format!("dw-{version}-{system}"), &pack)?;
            make::line(&out, &edition, version, system, &sha, programs.iter().any(|(n, _)| n.starts_with("dw-care")))?;
            Ok((format!("PACK: OK {} files {} sha256 {sha}", file.display(), pack.len()), 0))
        }
        "ready" => {
            let (edition, version) = (of()?, words.need("--version")?);
            let seen = ready::look(&repo, words.need("--rev").unwrap_or("HEAD"))?;
            let bad = ready::judge(&edition, version, &seen, "");
            let mut lines: Vec<String> = bad.iter().map(|(name, why)| format!("NOT READY {name}: {why}")).collect();
            lines.push(format!("READY: {} {version} ({} ms)", if bad.is_empty() { "OK".into() } else { format!("NO {}", bad.len()) }, begun.elapsed().as_millis()));
            Ok((lines.join("\n"), i32::from(!bad.is_empty())))
        }
        "next" => Ok((ready::next(&of()?, &ready::look(&repo, "HEAD")?), 0)),
        "once" => ready::once(&repo, words.need("--name")?, more),
        _ => Err(String::new()),
    }
}

fn main() {
    let mut all: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let more = match all.iter().position(|w| w == "--") {
        Some(at) => all.split_off(at).into_iter().skip(1).collect(),
        None => Vec::new(),
    };
    let name = if all.is_empty() { String::new() } else { all.remove(0) };
    let code = match run(&name, &Words(all), &more) {
        Ok((text, code)) => {
            println!("{text}");
            code
        }
        Err(why) if why.is_empty() => {
            eprintln!("{HELP}");
            64
        }
        Err(why) => {
            eprintln!("dw-pack: {why}");
            1
        }
    };
    std::process::exit(code);
}
