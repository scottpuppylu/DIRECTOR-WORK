//! Names of files as one form: absolute, links followed, `/` between the parts, small letters on Windows; and the globs of the rules.
use crate::world::{env, home_dir, linked};
use rules::py;
use rules::re::I;
use rules::{Re, re};
#[allow(unused_imports)]
use crate::host::{self, *};
use std::sync::Arc;

pub use crate::host::WINDOWS;

/// `posixpath.dirname`
pub fn dirname(p: &str) -> String {
    match p.rfind('/') {
        None => String::new(),
        Some(at) => {
            let head = py::cut(p, 0, at + 1);
            let bare = head.trim_end_matches('/');
            if bare.is_empty() { head.to_owned() } else { bare.to_owned() }
        }
    }
}

pub fn last(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or("")
}

/// The last part whichever stroke is used.
pub fn name_of(p: &str) -> &str {
    p.rsplit(['/', '\\']).next().unwrap_or("")
}

pub fn exists(p: &str) -> bool {
    fs::symlink_metadata(p).is_ok()
}

pub fn is_dir(p: &str) -> bool {
    host::is_dir(p)
}

pub fn is_file(p: &str) -> bool {
    host::is_file(p)
}

pub fn is_link(p: &str) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}

pub fn is_abs(p: &str) -> bool {
    Path::new(p).is_absolute() || WINDOWS && p.starts_with(['/', '\\'])
}

/// `os.path.join` of a folder and one more part.
pub fn join(folder: &str, part: &str) -> String {
    // the path crate of the WASM build takes `..` away while it joins; Windows' own join keeps it
    #[cfg(target_arch = "wasm32")]
    if !part.starts_with(['/', '\\']) && !part.contains(':') {
        return format!("{folder}{}{part}", if folder.is_empty() || folder.ends_with(['/', '\\']) { "" } else { "\\" });
    }
    Path::new(folder).join(part).to_string_lossy().into_owned()
}

pub fn cwd() -> String {
    host::cwd().unwrap_or_else(|| ".".into())
}

/// A name as the file system reads it: no device form, no `:stream`. None: a device nobody can look into.
pub fn plain(path: &str) -> Option<String> {
    if !WINDOWS {
        return Some(path.to_owned());
    }
    let mut path = path.to_owned();
    if let Some(m) = re!(r"^(?:[\\/]{2}[?.][\\/]|\\\?\?\\)(.*)$", re::S).starts(&path) {
        let rest = m.g(1).to_owned();
        if re!(r"[A-Za-z]:[\\/]").starts(&rest).is_some() {
            path = rest;
        } else if re!(r"UNC[\\/]", I).starts(&rest).is_some() {
            path = format!("\\\\{}", py::cut(&rest, 4, rest.len()));
        } else {
            return None;
        }
    }
    let (drive, tail) = split_drive(&path);
    let clean = re!(r"([\\/]+)").split(tail).iter().enumerate().map(|(n, p)| if n % 2 == 0 { p.split(':').next().unwrap_or("").to_owned() } else { p.clone() }).collect::<String>();
    Some(format!("{drive}{clean}"))
}

/// `ntpath.splitdrive`
pub fn split_drive(p: &str) -> (&str, &str) {
    let stroke = |c: char| matches!(c, '/' | '\\');
    let b = p.as_bytes();
    if b.get(1) == Some(&b':') {
        return p.split_at_checked(2).unwrap_or(("", p));
    }
    if b.len() > 2 && p.starts_with(stroke) && p.get(1..2).is_some_and(|c| c.starts_with(stroke)) && !p.get(2..3).is_some_and(|c| c.starts_with(stroke)) {
        let Some(one) = p.get(2..).and_then(|t| t.find(stroke)).map(|n| n + 2) else { return ("", p) };
        let two = p.get(one + 1..).and_then(|t| t.find(stroke)).map(|n| n + one + 1);
        if two == Some(one + 1) {
            return ("", p);
        }
        return p.split_at_checked(two.unwrap_or(p.len())).unwrap_or(("", p));
    }
    ("", p)
}

#[cfg(any(windows, target_arch = "wasm32"))]
fn absolute(p: &str) -> Option<PathBuf> {
    host::absolute(p)
}

/// `os.path.abspath`: `..` taken out by its letters.
#[cfg(not(any(windows, target_arch = "wasm32")))]
fn absolute(p: &str) -> Option<PathBuf> {
    if p.contains('\0') {
        return None;
    }
    let mut out = PathBuf::from("/");
    for part in Path::new(&cwd()).join(p).components() {
        match part {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::Normal(n) => out.push(n),
            _ => {}
        }
    }
    Some(out)
}

fn unprefixed(p: &Path) -> PathBuf {
    let t = p.to_string_lossy();
    if let Some(r) = t.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{r}"));
    }
    t.strip_prefix(r"\\?\").map_or_else(|| p.to_path_buf(), PathBuf::from)
}

/// Links followed as far as the name exists; the rest stays as written.
pub fn real(p: &str) -> String {
    real_path(p, 0).map_or_else(|| p.to_owned(), |x| x.to_string_lossy().into_owned())
}

fn real_path(p: &str, depth: usize) -> Option<PathBuf> {
    // `a/link/..` : the link first, where the system reads it so
    let whole = if WINDOWS { absolute(p)? } else { Path::new(&cwd()).join(p) };
    if p.contains('\0') {
        return None;
    }
    let (mut head, mut tail): (&Path, Vec<_>) = (&whole, vec![]);
    loop {
        if let Ok(found) = fs::canonicalize(head) {
            let mut out = unprefixed(&found);
            out.extend(tail.iter().rev());
            return Some(out);
        }
        if depth < 32
            && let Ok(to) = fs::read_link(head)
        {
            let to = head.parent().unwrap_or(head).join(unprefixed(&to));
            let mut out = real_path(&to.to_string_lossy(), depth + 1)?;
            out.extend(tail.iter().rev());
            return Some(out);
        }
        match (head.parent(), head.file_name()) {
            (Some(up), Some(name)) => {
                tail.push(name);
                head = up;
            }
            (Some(up), None) if !WINDOWS => head = up,
            _ => return absolute(p),
        }
    }
}

pub fn norm_case(p: &str) -> String {
    if WINDOWS { p.replace('/', "\\").to_lowercase() } else { p.to_owned() }
}

/// The one form of a name, before its strokes are turned. None: it cannot be a name.
pub fn canonical(path: &str, folder: Option<&str>) -> Option<String> {
    let here = folder.map_or_else(cwd, str::to_owned);
    real_path(&join(&here, path), 0).map(|p| norm_case(&p.to_string_lossy()))
}

/// A path of a rule or of the tool's input.
pub fn rule_path(value: &str, folder: Option<&str>) -> String {
    let text = expand_user(&plain(value).unwrap_or_else(|| value.to_owned()));
    let full = canonical(&text, folder).unwrap_or_else(|| norm_case(&join(&folder.map_or_else(cwd, str::to_owned), &text)));
    full.replace('\\', "/")
}

/// A word of a line that names a path: `$HOME`, `%USERPROFILE%`, `$env:X`, `~` written out first.
pub fn arg_path(word: &str, folder: Option<&str>) -> String {
    let mut word = re!(r"\$\{env:(\w+)\}|\$env:(\w+)", I).sub(word, |m| env(m.first_group().unwrap_or("")).unwrap_or_else(|| m.whole().to_owned()));
    for var in ["HOME", "USERPROFILE"] {
        if env(var).is_none() {
            let pattern = format!(r"\$\{{{var}\}}|\${var}(?!\w)|%{var}%");
            if let Ok(re) = re::made(&pattern, if WINDOWS { I } else { 0 }) {
                word = re.sub(&word, |_| home_dir());
            }
        }
    }
    rule_path(&expand_vars(&word), folder)
}

pub fn expand_user(p: &str) -> String {
    let Some(rest) = p.strip_prefix('~') else { return p.to_owned() };
    let stroke = |c: char| c == '/' || WINDOWS && c == '\\';
    let (user, tail) = rest.split_at_checked(rest.find(stroke).unwrap_or(rest.len())).unwrap_or((rest, ""));
    if user.is_empty() {
        let home = home_dir();
        let home = if WINDOWS { home } else { home.trim_end_matches('/').to_owned() };
        let out = format!("{home}{tail}");
        return if out.is_empty() { "/".into() } else { out };
    }
    if !WINDOWS {
        return p.to_owned();
    }
    let (home, me) = (home_dir(), env("USERNAME").unwrap_or_default());
    if user == me {
        return format!("{home}{tail}");
    }
    if me != name_of(&home) {
        return p.to_owned();
    }
    let up = home.get(..home.len() - name_of(&home).len()).unwrap_or("");
    format!("{}{tail}", join(up, user))
}

pub fn expand_vars(text: &str) -> String {
    if !text.contains(['$', '%']) {
        return text.to_owned();
    }
    if !WINDOWS {
        return re!(r"\$(\w+|\{[^}]*\})", re::A).sub(text, |m| env(m.g(1).trim_matches(['{', '}'])).unwrap_or_else(|| m.whole().to_owned()));
    }
    let (mut out, mut i) = (String::new(), 0);
    let rest = |i: usize| text.get(i..).unwrap_or("");
    while let Some(c) = py::at(text, i) {
        i += c.len_utf8();
        match c {
            '\'' => {
                let end = rest(i).find('\'').map_or(text.len(), |n| i + n + 1);
                out.push('\'');
                out += py::cut(text, i, end);
                i = end;
            }
            '%' if rest(i).starts_with('%') => {
                out.push('%');
                i += 1;
            }
            '%' => match rest(i).find('%') {
                None => {
                    out.push('%');
                    out += rest(i);
                    i = text.len();
                }
                Some(n) => {
                    let name = py::cut(text, i, i + n);
                    out += &env(name).unwrap_or_else(|| format!("%{name}%"));
                    i += n + 1;
                }
            },
            '$' if rest(i).starts_with('$') => {
                out.push('$');
                i += 1;
            }
            '$' if rest(i).starts_with('{') => match rest(i).find('}') {
                None => {
                    out.push('$');
                    out += rest(i);
                    i = text.len();
                }
                Some(n) => {
                    let name = py::cut(text, i + 1, i + n);
                    out += &env(name).unwrap_or_else(|| format!("${{{name}}}"));
                    i += n + 1;
                }
            },
            '$' => {
                let n = rest(i).find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))).unwrap_or(rest(i).len());
                let name = py::cut(text, i, i + n);
                out += &env(name).unwrap_or_else(|| format!("${name}"));
                i += n;
            }
            c => out.push(c),
        }
    }
    out
}

// ---------------------------------------------------------------- globs

/// `fnmatch.fnmatchcase`
pub fn fits(name: &str, pattern: &str) -> bool {
    let (n, p): (Vec<char>, Vec<char>) = (name.chars().collect(), pattern.chars().collect());
    let (mut i, mut j, mut star) = (0, 0, None);
    loop {
        let here = match (n.get(i), p.get(j)) {
            (None, None) => return true,
            (_, Some('*')) => {
                star = Some((j, i));
                j += 1;
                continue;
            }
            (None, _) => return false,
            (Some(_), None) => None,
            (Some(_), Some('?')) => Some(1),
            (Some(c), Some('[')) => one_of(*c, p.get(j..).unwrap_or(&[])),
            (Some(c), Some(x)) => (c == x).then_some(1),
        };
        if let Some(wide) = here {
            i += 1;
            j += wide;
        } else if let Some((at, from)) = star {
            star = Some((at, from + 1));
            (i, j) = (from + 1, at + 1);
        } else {
            return false;
        }
    }
}

/// `[seq]` on one character: how wide the part of the pattern is, when it fits.
fn one_of(c: char, p: &[char]) -> Option<usize> {
    let not = p.get(1) == Some(&'!');
    let from = 1 + usize::from(not);
    let Some(end) = (from + 1..p.len()).find(|k| p.get(*k) == Some(&']')) else { return (c == '[').then_some(1) };
    let set = p.get(from..end)?;
    let (mut k, mut hit) = (0, false);
    while let Some(a) = set.get(k) {
        match (set.get(k + 1), set.get(k + 2)) {
            (Some('-'), Some(b)) => {
                hit |= (*a..=*b).contains(&c);
                k += 3;
            }
            _ => {
                hit |= *a == c;
                k += 1;
            }
        }
    }
    (hit != not).then_some(end + 1)
}

pub fn wild(text: &str) -> bool {
    text.contains(['*', '?', '['])
}

/// The names a path with wildcards stands for (no `**`), at most `most`.
pub fn glob(pattern: &str, hidden: bool, most: usize) -> Vec<String> {
    globbed(pattern, hidden, most).into_iter().map(|f| f.0).collect()
}

/// The same, and for each whether it is a link, as the folder itself says: no file is opened for it.
fn globbed(pattern: &str, hidden: bool, most: usize) -> Vec<(String, bool)> {
    let parts: Vec<&str> = pattern.split(['/', '\\']).collect();
    let fixed = parts.iter().position(|p| wild(p)).unwrap_or(parts.len());
    let mut found = vec![(parts.get(..fixed).unwrap_or(&[]).join("/"), true)];
    for part in parts.get(fixed..).unwrap_or(&[]) {
        let mut next = vec![];
        for (base, _) in &found {
            let at = |n: &str| if base.is_empty() && fixed == 0 { n.to_owned() } else { format!("{base}/{n}") };
            if !wild(part) {
                let whole = at(part);
                next.extend(exists(&whole).then_some((whole, true)));
                continue;
            }
            let folder = if base.is_empty() { if fixed == 0 { "." } else { "/" } } else { base.as_str() };
            let folder = if folder.ends_with(':') { format!("{folder}/") } else { folder.to_owned() };
            let fold = |t: &str| if WINDOWS { t.to_lowercase() } else { t.to_owned() };
            for e in fs::read_dir(folder).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if fits(&fold(&n), &fold(part)) && (hidden || !n.starts_with('.') || part.starts_with('.')) {
                    next.push((at(&n), e.file_type().is_ok_and(|t| t.is_symlink())));
                }
            }
        }
        found = next;
    }
    if fixed == parts.len() {
        found.retain(|f| exists(&f.0));
    }
    found.sort();
    found.truncate(most);
    found
}

const CLAUDE_CONFIG: &str = "{claude_config}/";

/// A glob of the rules: `**/`, `**`, `*`, `?`, `~/`, `{claude_config}/`.
pub fn glob_regex(glob: &str, home: &str) -> Option<Arc<Re>> {
    let glob = glob.replace('\\', "/");
    let home = re::escape(home.trim_end_matches('/'));
    let (rest, mut out) = if let Some(rest) = glob.strip_prefix(CLAUDE_CONFIG) {
        let moved = env("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()).map(|d| format!("|{}", re::escape(rule_path(&d, None).trim_end_matches('/')))).unwrap_or_default();
        (rest, format!(r"(?:{home}/\.claude{moved})/"))
    } else if let Some(rest) = glob.strip_prefix("~/") {
        (rest, format!("{home}/"))
    } else {
        (glob.as_str(), String::new())
    };
    let mut i = 0;
    while let Some(c) = py::at(rest, i) {
        let (part, wide) = if py::on(rest, i, "**/") {
            ("(?:.*/)?".to_owned(), 3)
        } else if py::on(rest, i, "**") {
            (".*".to_owned(), 2)
        } else {
            (match c { '*' => "[^/]*".to_owned(), '?' => "[^/]".to_owned(), c => re::escape(&c.to_string()) }, c.len_utf8())
        };
        out += &part;
        i += wide;
    }
    re::made(&out, if WINDOWS { I } else { 0 }).ok()
}

fn glob_is(glob: &str, target: &str, home: &str) -> bool {
    glob_regex(glob, home).is_some_and(|re| re.is(target))
}

/// The target, and its name below the folder of the conversations when a link leads there.
fn both_places(target: &str, home: &str) -> Vec<String> {
    let mut out = vec![target.to_owned()];
    let moved = env("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()).map(|d| rule_path(&d, None).trim_end_matches('/').to_owned());
    for base in [format!("{}/.claude", home.trim_end_matches('/'))].into_iter().chain(moved) {
        let base = format!("{base}/projects");
        for (real, at) in linked(&base, || {
            let mut links: Vec<_> = project_links(&base).into_iter().map(|(name, real)| (real, format!("{base}/{name}"))).collect();
            links.push((self::real(&base), base.clone()));
            links.into_iter().map(|(real, at)| (rule_path(&real, None).trim_end_matches('/').to_owned(), at)).collect()
        }) {
            if real != at && (target.trim_end_matches('/') == real || target.starts_with(&format!("{real}/"))) {
                out.push(format!("{at}{}", target.get(real.len()..).unwrap_or("")));
            }
        }
        if target.to_lowercase().ends_with(".jsonl") {
            out.extend(linked(&format!("{base}/*"), || transcript_links(&base)).into_iter().filter(|(real, _)| real == target).map(|(_, at)| at));
        }
    }
    out
}

/// The links and junctions in the folder of the conversations: name, where it leads.
fn project_links(projects: &str) -> Vec<(String, String)> {
    let mut found = vec![];
    for child in fs::read_dir(projects).into_iter().flatten().flatten() {
        if child.file_type().is_ok_and(|t| !t.is_symlink()) {
            continue;
        }
        let at = child.path().to_string_lossy().into_owned();
        let real = self::real(&at);
        if is_dir(&real) && Path::new(&real).parent().is_some() {
            found.push((child.file_name().to_string_lossy().into_owned(), real));
        }
    }
    found
}

#[cfg(windows)]
pub fn is_reparse(p: &str) -> bool {
    use std::os::windows::fs::MetadataExt as _;
    fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink() || m.file_attributes() & 0x400 != 0)
}

#[cfg(target_arch = "wasm32")]
pub fn is_reparse(p: &str) -> bool {
    fs::is_reparse(p)
}

#[cfg(not(any(windows, target_arch = "wasm32")))]
pub fn is_reparse(p: &str) -> bool {
    is_link(p)
}

fn transcript_links(base: &str) -> Vec<(String, String)> {
    let mut found = vec![];
    for folder in fs::read_dir(base).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) || e.path().is_dir()) {
        for e in fs::read_dir(folder.path()).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if e.file_type().is_ok_and(|t| t.is_symlink()) && name.to_lowercase().ends_with(".jsonl") {
                let at = e.path().to_string_lossy().into_owned();
                found.push((rule_path(&self::real(&at), None), format!("{base}/{}/{name}", folder.file_name().to_string_lossy())));
            }
        }
    }
    found
}

pub fn globs_match<G: AsRef<str>, X: AsRef<str>>(globs: &[G], excepts: &[X], target: &str, home: &str) -> bool {
    let of_projects = |g: &str| {
        re!(r"(?:~/\.claude|\{claude_config\})/projects(?:/[^/]*/?|$)").starts(g).is_some_and(|m| {
            if m.end() == g.len() { is_dir(target) } else { glob_is(&format!("**/{}", py::cut(g, m.end(), g.len())), target, home) }
        })
    };
    let places = if globs.iter().map(AsRef::as_ref).chain(excepts.iter().map(AsRef::as_ref)).any(of_projects) { both_places(target, home) } else { vec![target.to_owned()] };
    let hit = |g: &str| places.iter().any(|p| glob_is(g, p, home));
    globs.iter().any(|g| hit(g.as_ref())) && !excepts.iter().any(|g| hit(g.as_ref()))
}

/// The files a word with wildcards stands for, in the form of a rule's path; asked once for all the rules of an action.
fn reached(full: &str) -> Vec<(String, String)> {
    linked(&format!("glob:{full}"), || {
        let mut folders = std::collections::HashMap::<String, String>::new();
        let short = |n: &str| n.contains('~') || n.ends_with(['.', ' ']); // a second name of another file
        globbed(full, true, 500).into_iter().map(|(f, link)| match f.rsplit_once('/') {
            Some((up, name)) if !link && !up.is_empty() && !short(name) => {
                let up = folders.entry(up.to_owned()).or_insert_with(|| rule_path(&format!("{up}/"), None));
                (format!("{}/{}", up.trim_end_matches('/'), if WINDOWS { name.to_lowercase() } else { name.to_owned() }), String::new())
            }
            _ => (rule_path(&f, None), String::new()),
        }).collect()
    })
}

/// Does a word of a line reach a file the globs name, also through a wildcard of its own?
pub fn path_word_hit(globs: &[String], excepts: &[String], word: &str, folder: Option<&str>, home: &str) -> bool {
    let full = arg_path(word, folder);
    if globs_match(globs, excepts, &full, home) {
        return true;
    }
    if !wild(word) {
        return false;
    }
    if reached(&full).iter().any(|(f, _)| globs_match(globs, excepts, f, home)) {
        return true;
    }
    let parts: Vec<&str> = full.split('/').collect();
    if !re!(r"[^*?\[\]]{2}").has(parts.last().unwrap_or(&"")) {
        return false;
    }
    for g in globs {
        let written = re!(r"\*\*/").sub(&g.replace('\\', "/"), |_| String::new());
        let written = written.strip_prefix("~/").unwrap_or(&written).to_owned();
        let sample = written.replace("**", "x").replace(['*', '?'], "x");
        let names: Vec<&str> = sample.split('/').filter(|s| !s.is_empty()).collect();
        let Some(cut) = parts.len().checked_sub(names.len()).filter(|_| !names.is_empty()) else { continue };
        let (head, tail) = parts.split_at_checked(cut).unwrap_or((&[], &[]));
        let same = names.iter().zip(tail).all(|(s, t)| fits(&s.to_lowercase(), &t.to_lowercase()));
        if same && tail.iter().any(|t| wild(t)) && names_secret(&written, tail) && globs_match(globs, excepts, &[head, &names].concat().join("/"), home) {
            return true;
        }
    }
    false
}

/// Does what is written beside the wildcards say enough to mean this file?
fn names_secret(written: &str, tail: &[&str]) -> bool {
    let last = written.split('/').rfind(|s| !s.is_empty()).unwrap_or("");
    let body = last.strip_prefix('.').unwrap_or(last);
    let (stem, ext) = body.rsplit_once('.').map_or((body, String::new()), |(s, e)| (s, format!(".{e}")));
    let Some((end, before)) = tail.split_last() else { return false };
    if last == "**" || wild(stem) || before.iter().any(|t| !wild(t)) {
        return true;
    }
    re!(r"\*|\?|\[[^\]]*\]").split(&end.to_lowercase()).iter().any(|piece| {
        let piece = if !ext.is_empty() && !wild(&ext) { piece.strip_suffix(&ext.to_lowercase()).unwrap_or(piece) } else { piece };
        piece.chars().count() >= 2 && last.to_lowercase().contains(piece)
    })
}
