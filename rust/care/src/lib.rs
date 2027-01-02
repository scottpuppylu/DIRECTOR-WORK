//! Putting DW into a project, a new version, and is it well? main.rs of dw gives the words `install` and `health` to run() (until then: the program dw-care).
//! COMMANDS says for each one who calls it and when; a test wants every one of them there.
pub mod called;
pub mod disk;
pub mod health;
pub mod hide;
pub mod install;
pub mod more;
pub mod push;
pub mod remove;
pub mod tidy;
pub mod wake;
pub mod when;

/// Name, who calls it and when, the words it takes.
pub const COMMANDS: [(&str, &str, &[&str]); 5] = [
    ("install", "the user, once for a project and once for each new version; again when health says so. --hide FILE: one more file git must not see, nothing else is done", &["--project", "--director", "--pack", "--dry-run", "--undo", "--hide"]),
    ("health", "dw install at its end; the look at the start of a conversation, once a day; the user when something seems wrong. --latest: when he asks whether there is a newer version", &["--project", "--director", "--latest"]),
    ("remove", "the user, when he does not want DW in a project any more", &["--project", "--director", "--dry-run"]),
    ("tidy", "the AI, when health says that what every conversation reads is too long, and when a piece of work is closed", &["--project", "--director", "--file", "--keep", "--done", "--write"]),
    ("wake", "the AI, when it stops with work left: the time the platform gives for the quota (--reset), or its own (--at). Alone: what is written down", &["--project", "--director", "--window", "--reset", "--at", "--margin", "--off"]),
];
/// The words that stand alone.
const ALONE: [&str; 5] = ["--dry-run", "--undo", "--latest", "--write", "--off"];

pub struct Words(Vec<(String, Option<String>)>);

impl Words {
    /// A word nobody knows is an error: `--undoo` must not install.
    fn new(name: &str, all: &[String]) -> Result<Words, String> {
        let known = COMMANDS.iter().find(|c| c.0 == name).map(|c| c.2).unwrap_or_default();
        let (mut out, mut all) = (Vec::new(), all.iter());
        while let Some(word) = all.next() {
            if !known.contains(&word.as_str()) {
                return Err(format!("{name} 不認得 {word}；可以用：{}", known.join(" ")));
            }
            let value = if ALONE.contains(&word.as_str()) { None } else { Some(all.next().ok_or_else(|| format!("{word} 後面少了東西"))?.clone()) };
            out.push((word.clone(), value));
        }
        Ok(Words(out))
    }
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|(n, _)| n == name)?.1.as_deref()
    }
    pub fn has(&self, name: &str) -> bool {
        self.0.iter().any(|(n, _)| n == name)
    }
    pub fn all(&self, name: &str) -> Vec<String> {
        self.0.iter().filter(|(n, _)| n == name).filter_map(|(_, v)| v.clone()).collect()
    }
}

/// None: no command of this part. Some: what to say and the exit code (0 done, 1 not done, 64 wrong words).
pub fn run(name: &str, all: &[String]) -> Option<(String, i32)> {
    COMMANDS.iter().find(|c| c.0 == name)?;
    let words = match Words::new(name, all) {
        Ok(w) => w,
        Err(why) => return Some((format!("DW: {why}"), 64)),
    };
    let done = if name == "health" {
        health::health(&words)
    } else if name == "remove" {
        remove::remove(&words)
    } else if name == "tidy" {
        tidy::tidy(&words)
    } else if name == "wake" {
        wake::wake(&words)
    } else if words.has("--hide") {
        hide_it(&words)
    } else {
        install::install(&words)
    };
    Some(done.unwrap_or_else(|why| (format!("DW: {why}"), 1)))
}

fn hide_it(words: &Words) -> Result<(String, i32), String> {
    let place = disk::place(std::path::Path::new(words.get("--project").unwrap_or(".")), None)?;
    let wired = [(".claude/settings.local.json", true), (".codex/hooks.json", false), (".agents/hooks.json", false)];
    let settings: Vec<&str> = wired.iter().filter(|(f, always)| *always || place.project.join(f).is_file()).map(|(f, _)| *f).collect();
    let rows = hide::hide(&place.project, &settings, &words.all("--hide"), words.has("--dry-run"))?;
    let worst = [hide::State::Fail, hide::State::Todo].into_iter().find(|s| rows.iter().any(|r| r.state == *s));
    let word = match worst { Some(hide::State::Fail) => "FAIL", Some(_) => "TODO", None => "DONE" };
    Ok((rows.iter().map(hide::Row::line).chain([format!("DW_HIDE: {word}")]).collect::<Vec<_>>().join("\n"), i32::from(worst.is_some())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_is_known_and_has_its_moment() {
        assert!(run("install", &["--undoo".into()]).is_some_and(|d| d.1 == 64));
        assert!(run("install", &["--project".into()]).is_some_and(|d| d.1 == 64));
        assert!(run("nothing", &[]).is_none());
        assert!(COMMANDS.iter().all(|c| c.1.len() > 20 && !c.2.is_empty()));
    }
}
