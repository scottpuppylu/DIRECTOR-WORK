//! A commit is read through git itself, never the files as they lie in the folder: line ends, a forgotten change or a stray file cannot get into a pack.
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub struct Repo(pub PathBuf);

/// One file of a commit.
pub struct Entry {
    pub path: String,
    pub runs: bool,
    id: String,
}

impl Repo {
    pub fn of(path: &Path) -> Repo {
        Repo(path.to_path_buf())
    }

    pub fn git(&self, args: &[&str]) -> Result<String, String> {
        let done = Command::new("git").arg("-C").arg(&self.0).args(args).stdin(Stdio::null()).output().map_err(|e| format!("git: {e}"))?;
        if done.status.success() {
            Ok(String::from_utf8_lossy(&done.stdout).into_owned())
        } else {
            Err(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&done.stderr).trim()))
        }
    }

    pub fn commit(&self, rev: &str) -> Result<String, String> {
        Ok(self.git(&["rev-parse", "--verify", &format!("{rev}^{{commit}}")])?.trim().to_string())
    }

    pub fn entries(&self, commit: &str) -> Result<Vec<Entry>, String> {
        let mut all = Vec::new();
        for line in self.git(&["ls-tree", "-r", "-z", commit])?.split('\0').filter(|l| !l.is_empty()) {
            let (head, path) = line.split_once('\t').ok_or_else(|| format!("git ls-tree: {line}"))?;
            let mut head = head.split(' ');
            let (mode, kind, id) = (head.next().unwrap_or(""), head.next().unwrap_or(""), head.next().unwrap_or(""));
            if kind != "blob" || !matches!(mode, "100644" | "100755") {
                return Err(format!("{path} is not a plain file ({mode} {kind}): a pack holds files only"));
            }
            all.push(Entry { path: path.into(), runs: mode == "100755", id: id.into() });
        }
        Ok(all)
    }

    /// The bytes of ENTRIES, in their order, out of one git.
    pub fn read(&self, entries: &[&Entry]) -> Result<Vec<Vec<u8>>, String> {
        let fail = |e: std::io::Error| format!("git cat-file: {e}");
        let mut child = Command::new("git").arg("-C").arg(&self.0).args(["cat-file", "--batch"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(fail)?;
        let (Some(mut ask), Some(say)) = (child.stdin.take(), child.stdout.take()) else { return Err("git cat-file: no pipe".into()) };
        let ids: String = entries.iter().map(|e| format!("{}\n", e.id)).collect();
        let writer = std::thread::spawn(move || ask.write_all(ids.as_bytes()));
        let (mut say, mut out) = (BufReader::new(say), Vec::new());
        for entry in entries {
            let mut head = String::new();
            say.read_line(&mut head).map_err(fail)?;
            let size: usize = head.trim().rsplit(' ').next().and_then(|n| n.parse().ok()).ok_or_else(|| format!("{}: git answers {head:?}", entry.path))?;
            let mut bytes = vec![0; size + 1]; // and the line end git puts behind it
            say.read_exact(&mut bytes).map_err(fail)?;
            bytes.truncate(size);
            out.push(bytes);
        }
        let _ = writer.join();
        if child.wait().map_err(fail)?.success() { Ok(out) } else { Err("git cat-file failed".into()) }
    }

    pub fn show(&self, commit: &str, path: &str) -> Option<String> {
        self.git(&["show", &format!("{commit}:{path}")]).ok()
    }
}
