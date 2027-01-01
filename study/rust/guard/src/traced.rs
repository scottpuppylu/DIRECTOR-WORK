//! What a line would show of a file with keys: the files a secret went into, and the rules that name one.
use crate::cmds::{Opt, is_in, path_candidates, path_words, search_opt};
use crate::lex::parse_seps;
use crate::paths::{arg_path, fits, is_dir, name_of, wild};
use crate::rule::{Rule, matched_text, shell_match};
use crate::tables::COPY_VERBS;
use crate::word::{Args, Shell, Values, Word, nth};
use crate::writes::written_words;
use rules::re;
use rules::re::{I, M, S, made};
use std::rc::Rc;

pub const MOVERS: &[&str] = &["mv", "move", "move-item", "mi", "ren", "rename-item", "rni"];
pub const KEPT_BYTES: u64 = 8 * 1024 * 1024;
/// stands for "a secret an earlier command wrote"
pub const EARLIER: &str = "(earlier)";

const SHOW_FILE: &[&str] = &[
    "get-content", "gc", "cat", "type", "select-string", "sls", "findstr", "more", "less", "head", "tail", "tac", "nl", "bat", "batcat", "grep", "egrep", "fgrep", "rg", "sed", "gsed", "awk", "gawk", "cut", "sort", "uniq", "strings", "xxd", "od", "hexdump", "format-hex", "fhx", "base64", "base32", "rev", "fold", "fmt",
    "column", "paste", "tr", "diff", "comm", "jq", "yq", "dd", "pr", "expand", "import-csv", "ipcsv", "import-clixml",
];

pub fn shows_file(name: &str) -> bool {
    is_in(SHOW_FILE, name)
}

/// `grep -q`, `sed -i`: reads a file and shows nothing of it.
pub fn shows_nothing(name: &str, rest: &[Word]) -> bool {
    let quiet = match name {
        "grep" | "egrep" | "fgrep" | "rg" => re!(r"-[A-Za-z]*[qclL][A-Za-z]*|--(?:quiet|silent|count|files-with(?:out)?-match(?:es)?)"),
        "sed" | "gsed" => re!(r"-i.*|--in-place.*"),
        _ => return false,
    };
    rest.iter().any(|w| quiet.is(w))
}

fn screen(w: &str) -> bool {
    re!(r"(?i)/dev/(?:stdout|stderr|tty|console|fd/\d+)|/proc/[^/]+/fd/\d+|(?:[\\/]{2}\.[\\/])?con(?:out\$)?:?").is(w)
}

/// How a secret comes through: its file was named, its text goes on, or a command ran on it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum How {
    Name,
    File,
    Ran,
}

/// A secret on its way: the rule that names it ("name": a name holds one) and where it came from.
#[derive(Clone, PartialEq, Debug)]
pub struct Hit {
    pub rule: String,
    pub text: String,
    pub how: How,
}

impl Hit {
    pub fn new(rule: &str, text: String) -> Hit {
        Hit { rule: rule.to_owned(), text, how: How::Name }
    }
    pub fn how(self, how: How) -> Hit {
        Hit { how, ..self }
    }
}

/// The rules about secrets, asked about one command.
#[derive(Clone)]
pub struct Look {
    pub rules: Rc<Vec<Rule>>,
    pub cwd: Option<String>,
    pub home: String,
}

impl Look {
    /// Is this name (`$env:x`, `$local:x`) one that holds a secret?
    pub fn name(&self, text: &str) -> bool {
        self.rules.iter().flat_map(Rule::shells).filter(|m| m.shown && m.path_args.is_empty() && m.arg_search.is_empty()).flat_map(|m| &m.cmd).any(|c| made(c, I | S).is_ok_and(|r| r.is(text)))
    }
    /// The rule that stops this command in PowerShell.
    pub fn command(&self, name: &str, rest: &Args) -> Option<String> {
        self.rules.iter().find(|r| r.shells().any(|m| (!m.path_args.is_empty() || !m.shown) && shell_match(m, name, rest, self.cwd.as_deref(), &self.home))).map(|r| r.id.clone())
    }
    /// The rule that stops this command in bash, when it is no matter of a file.
    pub fn bash(&self, name: &str, rest: &Args) -> Option<Hit> {
        self.rules.iter().find_map(|r| {
            let m = r.shells().find(|m| m.path_args.is_empty() && shell_match(m, name, rest, self.cwd.as_deref(), &self.home))?;
            Some(Hit::new(&r.id, matched_text(m, name, rest, self.cwd.as_deref(), &self.home)))
        })
    }
    /// The rule that names this file.
    pub fn file(&self, word: &str) -> Option<String> {
        let one: Args = vec![Word::from(word)].into();
        self.rules.iter().find(|r| r.shells().any(|m| !m.path_args.is_empty() && shell_match(m, "cat", &one, self.cwd.as_deref(), &self.home))).map(|r| r.id.clone())
    }
}

/// What a search would print.
struct Asked {
    patterns: Vec<String>,
    case: bool,
    unknown: bool,
    only: Vec<String>,
    but: Vec<String>,
}

fn last_part(p: &str) -> &str {
    p.trim_matches('/').rsplit('/').next().unwrap_or("")
}

impl Asked {
    fn reads(&self, path: &str) -> bool {
        let parts: Vec<&str> = path.split('/').collect();
        let named = |globs: &[String], names: &[&str]| globs.iter().any(|g| names.iter().any(|n| fits(n, last_part(g))));
        (self.only.is_empty() || named(&self.only, parts.last().map_or(&[], std::slice::from_ref))) && !named(&self.but, &parts)
    }
    fn finds(&self, path: &str) -> bool {
        if self.unknown || self.patterns.is_empty() {
            return true;
        }
        let Some(raw) = read_some(path) else { return true };
        let text = match raw.get(..2) {
            Some([0xff, 0xfe]) => utf16(&raw, u16::from_le_bytes),
            Some([0xfe, 0xff]) => utf16(&raw, u16::from_be_bytes),
            _ => String::from_utf8_lossy(&raw).into_owned(),
        };
        self.patterns.iter().any(|p| made(p, M | if self.case { 0 } else { I }).map_or(true, |r| r.has(&text)))
    }
}

pub fn read_some(path: &str) -> Option<Vec<u8>> {
    use std::io::Read as _;
    #[cfg(target_arch = "wasm32")]
    return crate::host::host(5, path, KEPT_BYTES.to_string().as_bytes()).ok();
    #[cfg(not(target_arch = "wasm32"))]
    {
    let mut out = vec![];
    std::fs::File::open(path).ok()?.take(KEPT_BYTES).read_to_end(&mut out).ok()?;
    Some(out)
    }
}

fn utf16(raw: &[u8], of: fn([u8; 2]) -> u16) -> String {
    let units: Vec<u16> = raw.get(2..).unwrap_or(&[]).chunks_exact(2).filter_map(|c| c.try_into().ok()).map(of).collect();
    String::from_utf16_lossy(&units)
}

fn asked(name: &str, rest: &[Word]) -> Asked {
    let mut out = Asked { patterns: vec![], case: true, unknown: false, only: vec![], but: vec![] };
    let (mut words, mut i, mut fixed): (Vec<&Word>, usize, bool) = (vec![], 0, is_in(&["fgrep", "findstr"], name));
    while let Some(word) = rest.get(i) {
        i += 1;
        if name == "findstr" {
            if word.len() > 1 && word.starts_with(['/', '-']) {
                let text: String = word.chars().skip(1).collect();
                let (key, value) = text.split_once(':').unwrap_or((&text, ""));
                match key.to_lowercase().as_str() {
                    "i" => out.case = false,
                    "v" | "g" | "r" => out.unknown = true,
                    "c" => out.patterns.push(value.to_owned()),
                    _ => {}
                }
            } else {
                words.push(word);
            }
            continue;
        }
        if !word.starts_with('-') || *word == "-" || *word == "--" {
            if *word != "--" {
                words.push(word);
            }
            continue;
        }
        let (opt, kind, letters, mut value): (String, Option<Opt>, String, Option<String>);
        if word.starts_with("--") {
            let (o, v) = word.split_once('=').map_or((word.s.as_str(), None), |(o, v)| (o, Some(v.to_owned())));
            (opt, kind, letters, value) = (o.to_owned(), search_opt(name, o), o.to_owned(), v);
        } else {
            let found = word.char_indices().skip(1).find_map(|(k, c)| search_opt(name, &format!("-{c}")).map(|kind| (k, c, kind)));
            (opt, kind, letters, value) = match found {
                Some((k, c, kind)) => (format!("-{c}"), Some(kind), word.get(1..k).unwrap_or("").to_owned(), word.get(k + c.len_utf8()..).filter(|v| !v.is_empty()).map(str::to_owned)),
                None => (String::new(), None, word.chars().skip(1).collect(), None),
            };
        }
        if kind.is_some() && value.is_none() {
            value = Some(nth(rest, i).to_owned());
            i += 1;
        }
        let value = value.unwrap_or_default();
        let short = if letters.starts_with("--") { "" } else { letters.as_str() };
        out.case &= !(short.contains('i') || short.contains('S') && name == "rg" || letters == "--ignore-case" || letters == "--smart-case");
        fixed |= short.contains('F') || letters == "--fixed-strings";
        out.unknown |= short.contains('v') || letters == "--invert-match" || kind == Some(Opt::PatternFile);
        if kind == Some(Opt::Pattern) {
            out.patterns.push(value.clone());
        }
        if is_in(&["--include", "--glob", "--iglob", "-g"], &opt) && !value.is_empty() {
            let to = if value.starts_with('!') { &mut out.but } else { &mut out.only };
            to.push(value.trim_start_matches('!').to_owned());
        } else if is_in(&["--exclude", "--exclude-dir"], &opt) {
            out.but.push(value);
        }
    }
    if let (true, Some(one)) = (out.patterns.is_empty(), words.first()) {
        out.unknown |= one.unknown;
        out.patterns = if name == "findstr" { rules::py::split(one).into_iter().map(str::to_owned).collect() } else { vec![one.s.clone()] };
    }
    if fixed {
        out.patterns = out.patterns.iter().map(|p| re::escape(p)).collect();
    } else if name == "grep" && !rest.iter().any(|w| re!(r"-[A-Za-z]*[EP][A-Za-z]*|--(?:extended|perl)-regexp").is(w)) {
        out.patterns = out.patterns.iter().map(|p| re!(r"\\?[|(){}+?]").sub(p, |m| m.whole().strip_prefix('\\').map_or_else(|| format!("\\{}", m.whole()), str::to_owned))).collect();
    }
    out
}

/// A file with a secret in it.
#[derive(Clone, Debug)]
pub struct Held {
    key: String,
    pub real: String,
    pub hit: Hit,
    /// written by this line: the rule
    pub wrote: Option<String>,
    /// from an earlier call: the mark its text had, looked at again when it counts
    mark: Option<String>,
}

pub type Digest = Rc<dyn Fn(&str) -> Option<String>>;

/// The files a secret is in, as the line goes on.
#[derive(Clone)]
pub struct Files {
    pub cwd: String,
    pub held: Vec<Held>,
    pub sunk: bool,
    digest: Digest,
}

impl Files {
    pub fn new(cwd: Option<&str>, earlier: &[(String, String, String)], digest: Digest) -> Files {
        let held = earlier.iter().map(|(path, rule, mark)| Held { key: path.to_lowercase(), real: path.clone(), hit: Hit::new(rule, EARLIER.into()), wrote: None, mark: Some(mark.clone()) }).collect();
        Files { cwd: cwd.map_or_else(crate::paths::cwd, str::to_owned), held, sunk: false, digest }
    }

    fn is_same(&self, h: &Held) -> bool {
        h.mark.as_ref().is_none_or(|m| (self.digest)(&h.real).as_ref() == Some(m))
    }

    fn bare(word: &str) -> String {
        re!(r"(?i)^\$\{?pwd\}?[/\\]").sub(word, |_| String::new()).replace('\\', "/")
    }

    fn path(&self, word: &str) -> String {
        arg_path(&Files::bare(word), Some(&self.cwd)).to_lowercase()
    }

    /// The held files below a folder: key place, name below it, the folder's own name.
    fn below(&self, word: &str) -> Vec<(Held, String, String)> {
        let full = self.path(word);
        let top = full.trim_end_matches('/');
        let mut out = vec![];
        for h in &self.held {
            let parts: Vec<&str> = h.key.split('/').collect();
            for n in 1..parts.len() {
                let folder = parts.get(..n).unwrap_or(&[]).join("/");
                let here = folder == top || wild(top) && folder.matches('/').count() == top.matches('/').count() && fits(&folder, top);
                if here && self.is_same(h) {
                    let real: Vec<&str> = h.real.split('/').collect();
                    out.push((h.clone(), real.get(n..).unwrap_or(&[]).join("/"), real.get(n - 1).copied().unwrap_or("").to_owned()));
                    break;
                }
            }
        }
        out
    }

    /// `grep -r`, `rg`, `findstr /s`: a search that goes through folders.
    fn searched(&self, name: &str, rest: &Args) -> Option<Hit> {
        let deep = match name {
            "rg" => true,
            "findstr" => rest.iter().any(|w| re!("(?i)[/-]s").is(w)),
            "grep" | "egrep" | "fgrep" => rest.iter().any(|w| re!("-[A-Za-z]*[rR][A-Za-z]*|--(?:dereference-)?recursive|--directories=recurse").is(w)),
            _ => false,
        };
        if !deep || self.held.is_empty() {
            return None;
        }
        let (mut words, asked) = (path_words(name, rest), asked(name, rest));
        if words.is_empty() {
            words.push(".".into());
        }
        words.iter().find_map(|w| self.holds(&asked, w))
    }

    fn holds(&self, asked: &Asked, folder: &str) -> Option<Hit> {
        self.below(folder).into_iter().find(|(h, inner, _)| asked.reads(inner) && asked.finds(&h.real)).map(|(h, inner, _)| Hit { text: format!("{folder}/{inner} holds {}", h.hit.text), ..h.hit })
    }

    /// The search tool of a platform, asked for the text of the lines.
    pub fn below_asked(&self, given: &serde_json::Value) -> Option<Hit> {
        let text = |k: &str| given[k].as_str().unwrap_or("").to_owned();
        let glob = text("glob");
        let only = if glob.is_empty() || glob.contains('{') { vec![] } else { vec![glob] };
        let asked = Asked { patterns: Some(text("pattern")).filter(|p| !p.is_empty()).into_iter().collect(), case: given["-i"] != true, unknown: false, only, but: vec![] };
        self.holds(&asked, Some(text("path")).filter(|p| !p.is_empty()).as_deref().unwrap_or("."))
    }

    pub fn put(&mut self, words: &[Word], hit: &Hit) {
        for word in words.iter().flat_map(Word::texts).filter(|w| !w.is_empty()) {
            let (key, real) = (self.path(&word), arg_path(&word.replace('\\', "/"), Some(&self.cwd)));
            let new = Held { key, real, hit: hit.clone(), wrote: Some(hit.rule.clone()), mark: None };
            match self.held.iter_mut().find(|h| h.key == new.key) {
                Some(h) => *h = new,
                None => self.held.push(new),
            }
        }
    }

    /// The held files a word names. One whose text is another by now is held no more.
    fn find(&mut self, word: &str) -> Vec<String> {
        let full = self.path(word);
        let mut named: Vec<String> = self.held.iter().filter(|h| h.key == full).map(|h| h.key.clone()).collect();
        if named.is_empty() && wild(&full) {
            named = self.held.iter().filter(|h| fits(&h.key, &full)).map(|h| h.key.clone()).collect();
        }
        named.retain(|key| {
            let Some(at) = self.held.iter().position(|h| h.key == *key) else { return false };
            let same = self.held.get(at).is_some_and(|h| self.is_same(h));
            if !same {
                self.held.remove(at);
            } else if let Some(h) = self.held.get_mut(at) {
                h.mark = None;
            }
            same
        });
        named
    }

    pub fn get(&mut self, words: &[Word]) -> Option<Hit> {
        words.iter().find_map(|word| {
            let key = self.find(word).into_iter().next()?;
            let hit = self.held.iter().find(|h| h.key == key)?.hit.clone();
            Some(if hit.text.contains(" holds ") { hit } else { Hit { text: format!("{} holds {}", word.s, hit.text), ..hit } })
        })
    }

    /// Something else is written into these files.
    pub fn written(&mut self, words: &[Word], adds: bool) {
        if self.held.is_empty() {
            return;
        }
        for key in words.iter().flat_map(Word::texts).filter(|w| !w.is_empty()).flat_map(|w| self.find(&w)).collect::<Vec<_>>() {
            if !adds {
                self.held.retain(|h| h.key != key);
            } else if let Some(h) = self.held.iter_mut().find(|h| h.key == key) {
                h.wrote = Some(h.hit.rule.clone());
            }
        }
    }

    /// `> raw`: what still comes out, now that it goes there.
    pub fn sink(&mut self, hit: Option<Hit>, raw: &str, values: &Values, shell: Shell, adds: bool) -> Option<Hit> {
        let found = parse_seps(&format!("x {raw}"), shell, &mut values.clone());
        let word = found.iter().flat_map(|(_, w)| w.w.iter().skip(1)).find(|w| !w.is_empty()).cloned().unwrap_or_else(|| raw.into());
        if raw.is_empty() || raw.starts_with('(') && shell == Shell::Bash || word.texts().iter().any(|a| screen(a)) {
            return hit;
        }
        match hit {
            None => self.written(&[word], adds),
            Some(hit) => {
                self.sunk = true;
                if !re!(r"(?i)\$null|\$\{null\}|nul:?|/dev/null").is(&word) {
                    self.put(&[word], &hit);
                }
            }
        }
        None
    }

    pub fn copied(&mut self, look: Option<&Look>, name: &str, rest: &Args) {
        let words = path_words(name, rest);
        let copies = is_in(COPY_VERBS, name);
        let mut to = if copies { written_words(name, rest, Some(&self.cwd)) } else { words.last().cloned().into_iter().collect() };
        if let (false, Some(one)) = (copies, to.first().cloned()) {
            if one.ends_with(['/', '\\']) || is_dir(&arg_path(&one, Some(&self.cwd))) {
                let base = one.trim_end_matches(['/', '\\']);
                to.extend(words.iter().take(words.len() - 1).map(|w| Word::from(format!("{base}/{}", name_of(w.trim_end_matches(['/', '\\']))))));
            }
        }
        let sources: Vec<Word> = path_candidates(name, rest).into_iter().filter(|w| !to.iter().any(|t| t.s == w.s)).collect();
        if !self.held.is_empty() {
            for (h, inner, folder) in sources.iter().flat_map(|w| self.below(w)).collect::<Vec<_>>() {
                let all: Vec<Word> = to.iter().flat_map(|d| [String::new(), format!("{folder}/")].map(|part| Word::from(format!("{}/{part}{inner}", d.trim_end_matches('/'))))).collect();
                self.put(&all, &h.hit);
            }
        }
        let named = look.filter(|_| is_in(MOVERS, name)).and_then(|l| sources.iter().find_map(|w| l.file(w)));
        if let Some(hit) = self.get(&sources).or_else(|| named.map(|rule| Hit::new(&rule, EARLIER.into()))) {
            self.put(&to, &hit);
        }
    }

    pub fn shown(&mut self, name: &str, rest: &Args) -> Option<Hit> {
        if !shows_file(name) || shows_nothing(name, rest) {
            if is_in(&["sed", "gsed"], name) {
                let words = written_words(name, rest, Some(&self.cwd));
                self.written(&words, true);
            }
            return None;
        }
        self.get(&path_candidates(name, rest)).or_else(|| self.searched(name, rest))
    }

    /// `cd`
    pub fn moved(&mut self, rest: &[Word]) {
        if let Some(to) = rest.iter().find(|w| !w.starts_with('-')).filter(|w| !w.is_empty() && !w.contains('$') && !w.unknown) {
            self.cwd = arg_path(to, Some(&self.cwd));
        }
    }
}
