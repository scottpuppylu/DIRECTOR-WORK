//! dw-pack: our own tool, never part of a pack. Called by .github/workflows/pack.yml on every push to the release branch, and by the person who releases.
use dw_pack::git::Repo;
use dw_pack::{edition, make, out, ready};
use std::path::PathBuf;
use std::time::Instant;

const HELP: &str = "dw-pack make --edition base|cld|cdx|agy|dsh --version V --system windows-x64|mac-arm64|linux-x64 --out DIR --program NAME=FILE [--program ..] [--repo DIR] [--also DIR] [--rev COMMIT]
                                            the pack of an edition, as a folder and as one .tar.gz; --also: the repository that has the adapters
dw-pack next [--try yes] [--repo DIR]                the next version; --try yes: the next one to try first (7.0.0-rc.1)
A release, in this order; every step can be run again:
dw-pack ready --version V [--repo DIR]               what one second can tell: name, GitHub, day, number, tag
dw-pack checked --slug OWNER/NAME [--repo DIR]       did pack.yml pass on this very commit? GitHub's record says it: then nothing is run again, and its packs are the ones
dw-pack sums --packs DIR --slug OWNER/NAME --version V --out OUT [--repo DIR]    passed there, and all fifteen packs of that run: whole, of this commit, and their hashes
dw-pack notes --edition E --version V --out OUT [--repo DIR]   what stands on the page of the release
dw-pack publish --edition E --version V --out OUT [--target BRANCH] [--execute]   says what it would do; --execute does it
dw-pack back --edition E --version V [--execute]     takes a release back: the one before is the latest again, this one nobody sees. Nothing is deleted
  exit codes: 0 done, 1 not done, 64 wrong words";

struct Words(Vec<String>);

impl Words {
    fn all(&self, name: &str) -> Vec<&str> {
        self.0.iter().zip(self.0.iter().skip(1)).filter(|(w, _)| *w == name).map(|(_, v)| v.as_str()).collect()
    }
    fn need(&self, name: &str) -> Result<&str, String> {
        self.all(name).first().copied().ok_or_else(|| format!("{name} is missing"))
    }
}

fn run(name: &str, words: &Words, execute: bool) -> Result<(String, i32), String> {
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
            if !out::SYSTEMS.contains(&system) {
                return Err(format!("--system windows-x64|mac-arm64|linux-x64, not {system}"));
            }
            let out = PathBuf::from(words.need("--out")?);
            let (file, sha) = make::write(&out, &edition.top(version, system), &pack)?;
            make::line(&out, &edition, version, system, &sha, programs.iter().any(|(n, _)| n.starts_with("dw-care")))?;
            Ok((format!("PACK: OK {} files {} sha256 {sha}", file.display(), pack.len()), 0))
        }
        "ready" => {
            let version = words.need("--version")?;
            let seen = ready::look(&repo, words.need("--rev").unwrap_or("HEAD"))?;
            let bad = ready::judge(version, &seen, "");
            let mut lines: Vec<String> = bad.iter().map(|(name, why)| format!("NOT READY {name}: {why}")).collect();
            lines.push(format!("READY: {} {version} ({} ms)", if bad.is_empty() { "OK".into() } else { format!("NO {}", bad.len()) }, begun.elapsed().as_millis()));
            Ok((lines.join("\n"), i32::from(!bad.is_empty())))
        }
        "next" => Ok((ready::next(&ready::look(&repo, "HEAD")?, words.need("--try").is_ok())?, 0)),
        "checked" => {
            let commit = repo.commit(words.need("--rev").unwrap_or("HEAD"))?;
            Ok(match out::checked(words.need("--slug")?, "pack.yml", &commit)? {
                Some(run) => (format!("CHECKED: OK {commit} passed in run {run}, nothing has to run again. Its packs: gh run download {run} --repo {} --pattern 'pack-*' --dir PACKS", words.need("--slug")?), 0),
                None => (format!("CHECKED: NO {commit} has not passed yet"), 1),
            })
        }
        "sums" => Ok((out::sums(&PathBuf::from(words.need("--packs")?), words.need("--slug")?, words.need("--version")?, &repo.commit(words.need("--rev").unwrap_or("HEAD"))?, &PathBuf::from(words.need("--out")?))?, 0)),
        "notes" => Ok((out::notes(&of()?, words.need("--version")?, &repo, words.need("--rev").unwrap_or("HEAD"), &PathBuf::from(words.need("--out")?))?, 0)),
        "publish" => Ok((out::publish(&of()?, words.need("--version")?, words.need("--target").unwrap_or("main"), &PathBuf::from(words.need("--out")?), execute)?, 0)),
        "back" => Ok((out::back(&of()?, words.need("--version")?, execute)?, 0)),
        _ => Err(String::new()),
    }
}

fn main() {
    let mut all: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let execute = all.iter().any(|w| w == "--execute");
    all.retain(|w| w != "--execute");
    let name = if all.is_empty() { String::new() } else { all.remove(0) };
    let code = match run(&name, &Words(all), execute) {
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
