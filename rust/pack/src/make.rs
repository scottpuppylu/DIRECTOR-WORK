//! One commit and the list parts.tsv make the pack of an edition: a folder, and the same as one .tar.gz. No clock, no folder name of this computer goes in.
use crate::git::{Entry, Repo};
use crate::{Edition, ready};
use flate2::{Compression, GzBuilder};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const PARTS: &str = include_str!("../data/parts.tsv");

struct Part<'a> {
    who: &'a str,
    from: &'a str,
    to: &'a str,
}

fn parts() -> Vec<Part<'static>> {
    PARTS.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).map(|line| {
        let mut word = line.split('\t');
        Part { who: word.next().unwrap_or(""), from: word.next().unwrap_or(""), to: word.next().unwrap_or("") }
    }).collect()
}

/// Does PATH belong to FROM? What stands behind it then. A * matches one name; at the end, all that begins so.
fn below<'a>(path: &'a str, from: &str) -> Option<&'a str> {
    let Some((head, tail)) = from.split_once('*') else {
        let rest = path.strip_prefix(from)?;
        return (from.ends_with('/') || rest.is_empty()).then_some(rest);
    };
    let rest = path.strip_prefix(head)?;
    if tail.is_empty() {
        return Some(rest);
    }
    below(rest.get(rest.find('/')?..)?, tail)
}

pub struct File {
    pub bytes: Vec<u8>,
    pub runs: bool,
}
pub type Pack = BTreeMap<String, File>;

/// Which files of the commits go where. A line of the list that finds nothing is an error: a file that was renamed would be missing and nobody would know.
fn chosen<'a>(edition: &str, sources: &'a [(Repo, Vec<Entry>)]) -> Result<BTreeMap<String, (usize, &'a Entry)>, String> {
    let all = parts();
    let out = |path: &str| all.iter().any(|p| p.who == "-" && below(path, p.from).is_some());
    let mut found = BTreeMap::new();
    for part in all.iter().filter(|p| p.who == "all" || p.who == edition) {
        // the first place that has it: the adapters may still lie in a repository of their own
        let hit = sources.iter().enumerate().find_map(|(n, (_, entries))| {
            let of: Vec<(&Entry, &str)> = entries.iter().filter_map(|e| Some((e, below(&e.path, part.from)?))).filter(|(e, _)| !out(&e.path)).collect();
            (!of.is_empty()).then_some((n, of))
        });
        let (n, entries) = hit.ok_or_else(|| format!("parts.tsv: nothing is there for {}", part.from))?;
        for (entry, rest) in entries {
            if let Some((_, other)) = found.insert(format!("{}{rest}", part.to), (n, entry)) {
                return Err(format!("parts.tsv: {} and {} both become {}{rest}", other.path, entry.path, part.to));
            }
        }
    }
    Ok(found)
}

pub fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

impl Edition {
    /// How the version is called inside DW: two editions of one number can lie in one project, each in a folder of its own.
    pub fn name(&self, version: &str) -> String {
        if self.id == "base" { version.into() } else { format!("{version}+{}", self.id) }
    }
    /// The folder in the archive, and the archive.
    pub fn top(&self, version: &str, system: &str) -> String {
        if self.id == "base" { format!("dw-{version}-{system}") } else { format!("dw-{version}-{}-{system}", self.id) }
    }
}

/// The whole pack in memory. PROGRAMS: dw and what else is built, with the names they get.
pub fn pack(edition: &Edition, version: &str, repos: &[PathBuf], rev: &str, programs: &[(String, Vec<u8>)]) -> Result<Pack, String> {
    ready::fits(version)?;
    let version = &edition.name(version);
    let (mut sources, mut commits) = (Vec::new(), Vec::new());
    for (n, path) in repos.iter().enumerate() {
        let repo = Repo::of(path);
        let commit = repo.commit(if n == 0 { rev } else { "HEAD" })?;
        let entries = repo.entries(&commit)?;
        commits.push(commit);
        sources.push((repo, entries));
    }
    let found = chosen(edition.id, &sources)?;
    let mut files = Pack::new();
    for (n, (repo, _)) in sources.iter().enumerate() {
        let of: Vec<(&String, &Entry)> = found.iter().filter(|(_, (at, _))| *at == n).map(|(to, (_, e))| (to, *e)).collect();
        let bytes = repo.read(&of.iter().map(|(_, e)| *e).collect::<Vec<_>>())?;
        files.extend(of.into_iter().zip(bytes).map(|((to, e), bytes)| (to.clone(), File { bytes, runs: e.runs })));
    }
    for (name, bytes) in programs {
        files.insert(name.clone(), File { bytes: bytes.clone(), runs: true });
    }
    files.insert("VERSION".into(), File { bytes: format!("{version}\n").into_bytes(), runs: false });
    files.insert("tools/EDITION.json".into(), File { bytes: format!("{}\n", edition.row).into_bytes(), runs: false });
    let mut list = format!("pack\t{}\t{version}\t{}\n", edition.id, commits.join("+"));
    for (name, file) in &files {
        list += &format!("{}\t{}\t{name}\n", file.bytes.len(), sha(&file.bytes));
    }
    list += &format!("{}\t-\tend\n", files.len());
    files.insert("PACK".into(), File { bytes: list.into_bytes(), runs: false });
    Ok(files)
}

/// One ustar header: name, size and mode only; time 0, no owner.
fn header(name: &str, size: usize, runs: bool) -> Result<[u8; 512], String> {
    let (front, name) = if name.len() <= 100 {
        ("", name)
    } else {
        name.match_indices('/').map(|(at, _)| (name.get(..at).unwrap_or(""), name.get(at + 1..).unwrap_or(""))).find(|(a, b)| a.len() <= 155 && b.len() <= 100)
            .ok_or_else(|| format!("{name}: the name is too long for the archive"))?
    };
    let mut head = [0u8; 512];
    let set = |head: &mut [u8; 512], at: usize, text: &str| head.iter_mut().skip(at).zip(text.bytes()).for_each(|(h, b)| *h = b);
    let size = format!("{size:011o}");
    let fields = [(0, name), (100, if runs { "0000755" } else { "0000644" }), (108, "0000000"), (116, "0000000"), (124, size.as_str()), (136, "00000000000"),
        (148, "        "), (156, "0"), (257, "ustar"), (263, "00"), (345, front)];
    for (at, text) in fields {
        set(&mut head, at, text);
    }
    let sum: u32 = head.iter().map(|b| u32::from(*b)).sum();
    set(&mut head, 148, &format!("{sum:06o}\0 "));
    Ok(head)
}

pub fn archive(top: &str, pack: &Pack) -> Result<Vec<u8>, String> {
    let fail = |e: std::io::Error| format!("the archive: {e}");
    let mut out = GzBuilder::new().mtime(0).operating_system(255).write(Vec::new(), Compression::best());
    for (name, file) in pack {
        out.write_all(&header(&format!("{top}/{name}"), file.bytes.len(), file.runs)?).map_err(fail)?;
        out.write_all(&file.bytes).map_err(fail)?;
        out.write_all(&vec![0; file.bytes.len().next_multiple_of(512) - file.bytes.len()]).map_err(fail)?;
    }
    out.write_all(&[0; 1024]).map_err(fail)?;
    out.finish().map_err(fail)
}

/// Writes OUT/TOP/, OUT/TOP.tar.gz and its hash in a file beside it, as `sha256sum -c` reads it: what came down half is found before anything of it runs. Nothing that is there already is written over: a pack with this name may be one somebody has.
pub fn write(out: &Path, top: &str, pack: &Pack) -> Result<(PathBuf, String), String> {
    let (folder, file) = (out.join(top), out.join(format!("{top}.tar.gz")));
    if folder.exists() || file.exists() {
        return Err(format!("{} is there already: give another --out", folder.display()));
    }
    let fail = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    for (name, f) in pack {
        let to = folder.join(name);
        if let Some(up) = to.parent() {
            fs::create_dir_all(up).map_err(|e| fail(up, e))?;
        }
        fs::write(&to, &f.bytes).map_err(|e| fail(&to, e))?;
        #[cfg(unix)]
        if f.runs {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&to, fs::Permissions::from_mode(0o755)).map_err(|e| fail(&to, e))?;
        }
    }
    let bytes = archive(top, pack)?;
    fs::write(&file, &bytes).map_err(|e| fail(&file, e))?;
    let (sum, note) = (sha(&bytes), out.join(format!("{top}.tar.gz.sha256")));
    fs::write(&note, format!("{sum}  {top}.tar.gz\n")).map_err(|e| fail(&note, e))?;
    Ok((file, sum))
}

/// The line a user pastes: download, compare, unpack, install, with nothing but what the system brings; no script, so no setting of the system has to be loosened.
/// The hash stands in the line itself. It has to be read from the page of the project, not from beside the archive: who changes one there changes both.
/// CARE: until dw knows the word install, dw-care does it.
pub fn line(out: &Path, edition: &crate::Edition, version: &str, system: &str, sum: &str, care: bool) -> Result<(), String> {
    let (top, file) = (edition.top(version, system), "DIRECTOR/get/dw.tgz");
    let get = format!("-fsSL --create-dirs -o {file} {}/releases/download/v{}/{}.tar.gz", edition.word("repo"), version, top);
    let run = format!("DIRECTOR/get/{top}/{} install", if care { "dw-care" } else { "dw" });
    let check = if system.starts_with("mac") { "shasum -a 256" } else { "sha256sum" };
    let sh = format!("curl {get} && echo '{sum}  {file}' | {check} -c - && tar -xzf {file} -C DIRECTOR/get && {run}");
    let ps = format!("curl.exe {get}; if ($?) {{ if ((certutil -hashfile {file} SHA256) -contains '{sum}') {{ tar -xzf {file} -C DIRECTOR/get; if ($?) {{ {} }} }} else {{ Write-Error 'DW_GET: FAIL this is not the file of the page. Nothing was installed' }} }}",
        run.replace(" install", ".exe install"));
    let all = if system.starts_with("windows") { format!("PowerShell:\n```\n{ps}\n```\nGit Bash:\n```\n{sh}\n```\n") } else { format!("```\n{sh}\n```\n") };
    let name = format!("INSTALL-{system}.md");
    fs::write(out.join(&name), format!("# {} {version}, {system}: in the folder of the project\n{all}", edition.word("name"))).map_err(|e| format!("{name}: {e}"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn the_list() {
        assert_eq!(below("tools/a/b.py", "tools/"), Some("a/b.py"));
        assert_eq!(below("toolsx/a", "tools/"), None);
        assert_eq!(below("START.md", "START.md"), Some(""));
        assert_eq!(below("START.md.bak", "START.md"), None);
        assert!(below("adapters/codex/selftest_cdx.py", "adapters/*/selftest*").is_some());
        assert!(below("adapters/codex/fixtures/a/b", "adapters/*/fixtures/").is_some());
        assert!(below("adapters/codex/cdx_hook.py", "adapters/*/selftest*").is_none());
        for p in parts() {
            assert!(p.who == "-" || p.to.starts_with("tools/") || p.to.starts_with("adapters/"), "{}: dw puts only tools/ and adapters/ into a project", p.from);
            assert!(["all", "-", "cld", "cdx", "agy", "dsh"].contains(&p.who), "{}", p.who);
        }
    }

    #[test]
    fn long_names_and_modes() {
        let long = format!("{}/{}", "d".repeat(120), "f".repeat(90));
        let head = header(&long, 8, true).unwrap();
        assert_eq!(&head[..90], "f".repeat(90).as_bytes());
        assert_eq!(&head[345..465], "d".repeat(120).as_bytes());
        assert!(header(&"x".repeat(101), 0, false).is_err());
    }
}
