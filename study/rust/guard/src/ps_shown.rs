//! PowerShell: does this script print a secret? Its names, pipes, blocks and texts are followed far enough to say where a value goes.
use crate::cmds::{is_in, piped_paths, run_scripts};
use crate::lex::{parse_seps, ps_text};
use crate::traced::{Files, Hit, Look, MOVERS};
use crate::sh_shown::ShShown;
use crate::tables::{CD_WORDS, COPY_VERBS};
use crate::word::{Args, Shell, Values, Word, command_name};
use crate::writes::written_words;
use rules::py::{self, at, cut, find, on};
use rules::re;
use std::collections::BTreeMap;

const KEYWORD: &str = r"(?i)(?:if|elseif|else|while|for|foreach|switch|do|until|try|catch|finally|function|filter|begin|process|end|trap|param|class|enum|using)(?![\w-])";
const TARGET: &str = r"\$(?:\{([^}]+)\}|((?:[A-Za-z]\w*:)?[A-Za-z_]\w*))";
const HOST: &[&str] = &["write-host", "out-host", "oh", "out-default", "write-information", "write-warning", "write-verbose", "write-error", "write-debug"];
const ECHO: &[&str] = &[
    "write-output", "echo", "write", "out-string", "convertto-json", "convertto-csv", "convertto-xml", "convertto-html", "convertto-yaml", "convertfrom-securestring", "join-string", "select-object", "select", "where-object", "where", "?", "foreach-object", "foreach", "%", "sort-object", "sort", "tee-object", "tee", "group-object",
    "group", "get-unique", "gu", "format-list", "fl", "format-table", "ft", "format-wide", "fw", "format-custom", "fc", "format-hex", "fhx", "select-string", "sls", "findstr", "more", "cat", "type", "grep", "head", "tail", "uniq", "cut", "sed", "awk", "tr", "base64", "xxd", "od", "strings",
];
const PICK: &[&str] = &["select-object", "select", "format-list", "fl", "format-table", "ft", "format-wide", "fw", "foreach-object", "foreach", "%"];
const RUN_BLOCK: &[&str] = &["invoke-command", "icm", "foreach-object", "foreach", "%", "where-object", "where", "?"];
const PLAIN: &[&str] = &[
    "get-content", "gc", "cat", "type", "get-childitem", "gci", "ls", "dir", "get-item", "gi", "import-csv", "select-string", "sls", "get-date", "split-path", "join-path", "resolve-path", "get-location", "get-process", "get-command", "test-path", "new-object", "measure-object", "convertfrom-csv", "get-random",
];
const SAFE_MEMBER: &[&str] = &["length", "count", "gettype", "psobject", "keys", "name", "username", "domain", "contains", "startswith", "endswith", "equals", "indexof", "containskey", "exists", "compareto", "isnullorempty", "isnullorwhitespace", "ismatch"];
const COMPARE: &str = r"(?i)(?<![\w-])-[ic]?(?:eq|ne|gt|ge|lt|le|like|notlike|match|notmatch|contains|notcontains|in|notin|is|isnot|and|or|xor|not)(?![\w-])";
const TEXT_METHOD: &str = r"(?i)(?:to\w*string|fromsecurestring|get(?:bytes|string)|format|join|concat|replace|escape\w*|trim\w*|substring|ptrtostring\w*|securestringto\w*|unescape\w*|write|writeline|insert|append)";
const FILE_OUT: &[&str] = &["out-file", "set-content", "sc", "add-content", "ac", "tee-object", "tee", "new-item", "ni", "export-csv", "epcsv", "export-clixml"];
const NESTED: usize = 120;

fn two(text: &str, i: usize) -> usize {
    i + 1 + at(text, i + 1).map_or(1, char::len_utf8)
}

fn step(text: &str, i: usize) -> usize {
    i + at(text, i).map_or(1, char::len_utf8)
}

fn braced(text: &str, i: usize) -> usize {
    find(text, "}", i).map_or(text.len(), |e| e + 1)
}

fn quote_end(text: &str, i: usize) -> usize {
    let (q, mut i) = (at(text, i), i + 1);
    while let Some(c) = at(text, i) {
        if c == '`' && q == Some('"') {
            i = two(text, i);
        } else if q == Some('"') && on(text, i, "$(") {
            i = close(text, i + 1);
        } else if Some(c) == q {
            if at(text, i + 1) != q {
                return i + 1;
            }
            i += 2;
        } else {
            i += c.len_utf8();
        }
    }
    text.len()
}

/// Behind the bracket that closes what opens at `i`.
fn close(text: &str, mut i: usize) -> usize {
    let mut depth = 0i32;
    while let Some(c) = at(text, i) {
        if c == '`' {
            i = two(text, i);
        } else if matches!(c, '\'' | '"') {
            i = quote_end(text, i);
        } else if on(text, i, "${") {
            i = braced(text, i);
        } else {
            depth += i32::from("([{".contains(c)) - i32::from(")]}".contains(c));
            i += c.len_utf8();
            if depth <= 0 {
                return i;
            }
        }
    }
    text.len()
}

fn split<'t>(text: &'t str, seps: &[&str]) -> Vec<&'t str> {
    let (mut out, mut start, mut i) = (vec![], 0, 0);
    while let Some(c) = at(text, i) {
        if c == '`' {
            i = two(text, i);
            continue;
        }
        if matches!(c, '\'' | '"') {
            i = quote_end(text, i);
            continue;
        }
        if on(text, i, "${") {
            i = braced(text, i);
            continue;
        }
        if "([{".contains(c) {
            i = close(text, i);
            continue;
        }
        let sep = seps.iter().find(|s| on(text, i, s));
        if sep == Some(&"|") && on(text, i, "||") {
            i += 2;
            continue;
        }
        let goes_on = || py::rstrip(cut(text, start, i)).ends_with(['|', ',', '=', '+']) || py::lstrip(cut(text, i, text.len())).starts_with('|');
        match sep.filter(|s| **s != "\n" || !goes_on()) {
            Some(s) => {
                out.push(cut(text, start, i));
                i += s.len();
                start = i;
            }
            None => i += c.len_utf8(),
        }
    }
    out.push(cut(text, start, text.len()));
    out
}

#[derive(Clone, Copy, PartialEq, PartialOrd, Default, Debug)]
enum Level {
    #[default]
    Literal,
    Plain,
    Unknown,
}

#[derive(Clone)]
enum State {
    Secret(Hit),
    Is(Level),
}

pub struct PsShown<'a> {
    look: &'a Look,
    pub files: &'a mut Files,
    known: BTreeMap<String, State>,
    values: Values,
    found: Vec<Hit>,
    level: Level,
    steps: usize,
    deep: usize,
    piped: Vec<Word>,
    passed: Option<Hit>,
}

fn inside(text: &str, i: usize, end: usize) -> &str {
    cut(text, i + 1, end.saturating_sub(1).max(i + 1))
}

const ENDS: &[&str] = &[";", "\n", "&&", "||"];

/// What a script shows; None: it could not be followed to its end.
pub fn ps_shown(script: &str, look: &Look, files: &mut Files, deep: usize) -> Option<Vec<Hit>> {
    let mut x = PsShown { look, files, known: BTreeMap::new(), values: Values::new(), found: vec![], level: Level::Literal, steps: 0, deep, piped: vec![], passed: None };
    for s in split(&ps_text(script), ENDS) {
        if let Some(hit) = x.statement(s) {
            x.found.push(hit);
        }
    }
    (!x.over()).then_some(x.found)
}

impl PsShown<'_> {
    fn over(&self) -> bool {
        self.steps > 4000 || self.deep > NESTED
    }

    fn rise(&mut self, to: Level) {
        if to > self.level {
            self.level = to;
        }
    }

    fn output(&mut self, text: &str) -> Option<Hit> {
        self.deep += 1;
        if self.over() {
            return None;
        }
        let mut first = None;
        for s in split(text, ENDS) {
            let hit = self.statement(s);
            first = first.or(hit);
        }
        self.deep -= 1;
        first
    }

    fn statement(&mut self, text: &str) -> Option<Hit> {
        self.steps += 1;
        let text = py::strip(text);
        if self.over() || text.is_empty() {
            return None;
        }
        if let Some(word) = re!(KEYWORD).starts(text) {
            return self.keyword(&word.whole().to_lowercase(), cut(text, word.end(), text.len()));
        }
        if let Some(m) = re!(r"(?i)(return|throw|exit)(?![\w-])").starts(text) {
            return self.statement(cut(text, m.end(), text.len()));
        }
        let (targets, value) = assignment(text);
        if !targets.is_empty() {
            self.assign(&targets, value);
            return None;
        }
        self.pipeline(text)
    }

    fn keyword(&mut self, word: &str, text: &str) -> Option<Hit> {
        if is_in(&["param", "class", "enum", "using"], word) {
            return None;
        }
        self.deep += 1;
        let (mut first, mut i) = (None, 0);
        while let Some(c) = at(text, i).filter(|_| !self.over()) {
            if matches!(c, '\'' | '"') {
                i = quote_end(text, i);
                continue;
            }
            if c != '(' && c != '{' {
                i += c.len_utf8();
                continue;
            }
            let end = close(text, i);
            let inner = inside(text, i, end);
            if c == '{' {
                let hit = if word == "switch" { self.keyword("case", inner) } else { self.output(inner) };
                first = first.or(hit);
            } else if let Some(m) = (word == "foreach").then(|| re!(r"(?is)\s*(\$[\w:]+)\s+in\b(.*)").starts(inner)).flatten() {
                self.assign(&[m.g(1).to_owned()], m.g(2));
            } else {
                self.output(inner);
            }
            i = end;
        }
        if !self.over() {
            self.deep -= 1;
        }
        first
    }

    fn assign(&mut self, targets: &[String], value: &str) {
        self.deep += 1;
        if self.over() {
            return;
        }
        let (more, rest) = assignment(value);
        let mut value = value.to_owned();
        if let Some(one) = more.first() {
            self.assign(&more, rest);
            one.clone_into(&mut value);
        }
        let before = std::mem::take(&mut self.level);
        let block = py::strip(&value);
        let hit = if block.starts_with('{') { self.output(inside(block, 0, close(block, 0))) } else { self.statement(&value) };
        let state = hit.map_or(State::Is(self.level), State::Secret);
        self.level = before;
        let keep = targets.iter().any(|t| t == "+");
        for target in targets.iter().filter(|t| *t != "+") {
            let stays = match (self.known.get(&key(target)), &state) {
                (Some(State::Secret(_)), _) => true,
                (Some(State::Is(old)), State::Is(new)) => old > new,
                _ => false,
            };
            if !(keep && stays) {
                self.known.insert(key(target), state.clone());
            }
        }
        if let [one] = targets {
            parse_seps(&format!("{one} = {value}"), Shell::Ps, &mut self.values);
        }
        self.deep -= 1;
    }

    fn pipeline(&mut self, text: &str) -> Option<Hit> {
        let (mut carried, outer) = (None, self.piped.clone());
        for (k, part) in split(text, &["|"]).into_iter().enumerate() {
            let (part, outs) = if part.contains('>') { redirects(part) } else { (part.to_owned(), vec![]) };
            let part = py::strip(&part);
            if k == 0 && part.starts_with(|c: char| "$\"'([@,!+-".contains(c) || c.is_numeric()) {
                carried = self.expression(part, false);
            } else if !part.is_empty() {
                carried = self.command(part, carried);
            }
            for (raw, adds) in outs {
                carried = self.files.sink(carried, &raw, &self.values, Shell::Ps, adds);
            }
        }
        self.piped = outer;
        carried
    }

    /// The blocks and texts inside, for what they print on their own.
    fn groups(&mut self, text: &str) {
        let mut i = 0;
        while let Some(c) = at(text, i) {
            if c == '`' {
                i = two(text, i);
            } else if matches!(c, '\'' | '"') {
                let end = quote_end(text, i);
                if c == '"' {
                    self.string(inside(text, i, end));
                }
                i = end;
            } else if matches!(c, '(' | '{') {
                let end = close(text, i);
                self.output(inside(text, i, end));
                i = end;
            } else {
                i += c.len_utf8();
            }
        }
    }

    fn command(&mut self, text: &str, mut carried: Option<Hit>) -> Option<Hit> {
        let call = re!(r#"\s*[&.]\s*(?=[\s{'\"$(])"#).starts(text);
        let text = call.as_ref().map_or(text, |c| cut(text, c.end(), text.len()));
        if call.is_some() && text.starts_with('{') {
            return self.output(inside(text, 0, close(text, 0)));
        }
        let words = parse_seps(text, Shell::Ps, &mut self.values).into_iter().map(|(_, w)| w.w).find(|w| !w.is_empty())?;
        let (head, tail) = words.split_first()?;
        if call.is_some() && head.starts_with('$') {
            return if matches!(self.known.get(&key(head)), Some(State::Secret(_))) { self.name(head, "") } else { None };
        }
        let name = command_name(head);
        let mut rest = Args::from(tail);
        let args = re!(r#"\s*(?:'[^']*'|\"[^\"]*\"|\S+)"#).starts(text).map_or("", |m| cut(text, m.end(), text.len()));
        rest.piped = self.piped.clone();
        let rule = self.look.command(&name, &rest);
        let more = piped_paths(&name, &rest, Shell::Ps);
        self.piped.extend(more);
        if let Some(rule) = rule {
            let what = rest.iter().find(|w| !w.starts_with('-')).or(rest.piped.first()).map(|w| format!(" {}", w.s)).unwrap_or_default();
            return Some(Hit::new(&rule, format!("{name}{what}")));
        }
        let n = name.as_str();
        if is_in(CD_WORDS, n) {
            self.files.moved(&rest);
        }
        for (script, sh) in run_scripts(n, &rest) {
            let back = if sh == Shell::Ps {
                let back = ps_shown(&script, self.look, self.files, self.deep + 1);
                if back.is_none() {
                    self.steps = usize::MAX / 2;
                }
                back.and_then(|b| b.into_iter().next())
            } else {
                ShShown::new(None, self.files, self.deep + 1).inner(&script, sh)
            };
            if back.is_some() {
                return back;
            }
        }
        if is_in(FILE_OUT, n) {
            let hit = carried.clone().or_else(|| self.expression(args, true));
            if let Some(hit) = hit {
                let words = written_words(n, &rest, Some(&self.files.cwd));
                self.files.put(&words, &hit);
            } else if !self.files.held.is_empty() {
                let words = written_words(n, &rest, Some(&self.files.cwd));
                self.files.written(&words, is_in(&["add-content", "ac"], n) || rest.iter().any(|w| re!("(?i)-a(?:p|pp|ppe|ppen|ppend)?").is(w)));
            }
            return if is_in(&["tee-object", "tee"], n) { carried } else { None };
        }
        if is_in(COPY_VERBS, n) || is_in(MOVERS, n) {
            self.files.copied(Some(self.look), n, &rest);
        }
        let back = self.files.shown(n, &rest);
        if back.is_some() && !is_in(ECHO, n) {
            return back;
        }
        carried = carried.or(back);
        if is_in(HOST, n) {
            let hit = carried.or_else(|| self.expression(args, true));
            self.found.extend(hit);
            return None;
        }
        if is_in(&["get-variable", "gv"], n) {
            return rest.iter().filter(|w| !w.starts_with('-')).find_map(|w| self.name(&format!("${}", w.s), ""));
        }
        if is_in(&["set-variable", "sv", "new-variable", "nv"], n) {
            let hit = self.expression(args, true);
            if let (Some(to), Some(hit)) = (rest.iter().find(|w| !w.starts_with('-')), hit) {
                self.known.insert(key(to), State::Secret(hit));
            }
            return None;
        }
        if let Some(open) = args.find('{').filter(|_| is_in(RUN_BLOCK, n)) {
            let before = ["_", "psitem"].map(|k| (k, self.known.get(k).cloned()));
            for (k, _) in &before {
                self.known.insert((*k).to_owned(), carried.clone().map_or(State::Is(Level::Plain), State::Secret));
            }
            let hit = self.output(inside(args, open, close(args, open)));
            for (k, was) in before {
                match was {
                    Some(w) => self.known.insert(k.to_owned(), w),
                    None => self.known.remove(k),
                };
            }
            return if is_in(&["where-object", "where", "?"], n) { carried } else { hit };
        }
        if is_in(ECHO, n) {
            if is_in(&["select-string", "sls"], n) && rest.iter().any(|w| is_in(&["-quiet", "-q"], &w.to_lowercase())) {
                return None;
            }
            let own = self.expression(args, true);
            let picked: Vec<String> = rest.iter().filter(|w| !w.starts_with(['-', '$']) && !(!w.is_empty() && w.chars().all(char::is_numeric))).flat_map(|w| w.split(',').filter(|p| !p.is_empty()).map(str::to_lowercase).collect::<Vec<_>>()).collect();
            if is_in(PICK, n) && !picked.is_empty() && picked.iter().all(|p| is_in(SAFE_MEMBER, p)) {
                return None;
            }
            return carried.or(own);
        }
        if n == "new-object" && rest.iter().any(|w| w.to_lowercase().starts_with("-p")) {
            return self.expression(args, true);
        }
        self.rise(if is_in(PLAIN, n) { Level::Plain } else { Level::Unknown });
        self.groups(args);
        None
    }

    fn name(&mut self, target: &str, members: &str) -> Option<Hit> {
        let key = key(target);
        let mut full = if key.starts_with("env:") { format!("${key}") } else { format!("$local:{key}") };
        match self.known.get(&key) {
            Some(State::Secret(hit)) => return Some(hit.clone()),
            Some(State::Is(level)) => {
                let level = *level;
                self.rise(level);
                if level == Level::Literal || level == Level::Plain && members.is_empty() {
                    return None;
                }
                if level == Level::Plain {
                    "$local:_".clone_into(&mut full);
                }
            }
            None => {}
        }
        self.look.name(&(full + &members.to_lowercase())).then(|| Hit::new("name", format!("{target}{members}")))
    }

    fn string(&mut self, text: &str) -> Option<Hit> {
        let (mut hit, mut i) = (None, 0);
        while let Some(c) = at(text, i) {
            if c == '`' {
                i = two(text, i);
            } else if on(text, i, "$(") {
                let end = close(text, i + 1);
                if hit.is_none() {
                    hit = self.output(inside(text, i + 1, end));
                }
                i = end;
            } else if let Some(m) = (c == '$').then(|| re!(TARGET).at(text, i)).flatten() {
                if hit.is_none() {
                    hit = self.name(m.whole(), "");
                }
                i = m.end();
            } else {
                i += c.len_utf8();
            }
        }
        hit
    }

    /// `.Name.Trim()[0]` : the members, where they end, whether one of them gives nothing away.
    fn members(&mut self, text: &str, mut i: usize) -> (String, usize, bool) {
        let (mut names, mut safe) = (String::new(), false);
        self.passed = None;
        while i < text.len() {
            if let Some(m) = re!(r"\??\.(\w+)").at(text, i) {
                names = names + "." + m.g(1);
                safe |= is_in(SAFE_MEMBER, &m.g(1).to_lowercase());
                i = m.end();
                if on(text, i, "(") {
                    let end = close(text, i);
                    if re!(TEXT_METHOD).is(m.g(1)) {
                        let kept = self.passed.take();
                        let hit = self.expression(inside(text, i, end), false);
                        self.passed = hit.or(kept);
                    } else {
                        let kept = self.passed.take();
                        self.groups(cut(text, i, end));
                        self.passed = kept;
                    }
                    i = end;
                }
            } else if on(text, i, "[") {
                i = close(text, i);
            } else {
                break;
            }
        }
        (names, i, safe)
    }

    /// `[Kind]::Method(...)`
    fn fixed(&mut self, kind: &str, text: &str, i: usize) -> (Option<Hit>, usize) {
        let Some(m) = re!(r"::(\w+)").at(text, i) else { return (None, i + 2) };
        let (method, mut i, mut args) = (m.g(1).to_owned(), m.end(), "");
        if on(text, i, "(") {
            let end = close(text, i);
            args = inside(text, i, end);
            i = end;
        }
        let (low, way, mut hit) = (kind.to_lowercase(), method.to_lowercase(), None);
        let env = is_in(&["environment", "system.environment"], &low);
        if env && way == "getenvironmentvariable" {
            let literal = re!(r#"\s*(['\"])([\w()]+)\1"#).starts(args).map(|m| m.g(2).to_owned());
            let asked = literal.as_ref().map_or_else(|| "[environment]::getenvironmentvariables".to_owned(), |l| format!("$env:{}", l.to_lowercase()));
            if self.look.name(&asked) {
                hit = Some(Hit::new("name", literal.map_or_else(|| format!("[{kind}]::{method}"), |l| format!("$env:{l}"))));
            }
        } else if env && way == "getenvironmentvariables" {
            hit = Some(Hit::new("name", format!("[{kind}]::{method}")));
        } else if low.ends_with("file") && ["read", "openread", "opentext"].iter().any(|s| way.starts_with(s)) {
            let words = parse_seps(&format!("Get-Content {args}"), Shell::Ps, &mut self.values).into_iter().map(|(_, w)| w.w).find(|w| !w.is_empty()).unwrap_or_default();
            let what = words.get(1).cloned();
            if let Some(rule) = self.look.command("get-content", &words.get(1..).unwrap_or(&[]).into()) {
                hit = Some(Hit::new(&rule, format!("[{kind}]::{method} {}", what.as_ref().map_or("", |w| w.s.as_str()))));
            }
            hit = hit.or_else(|| self.files.get(&what.iter().flat_map(Word::texts).collect::<Vec<_>>()));
            self.rise(Level::Plain);
        } else if low.ends_with("file") && (way.starts_with("write") || way.starts_with("append")) {
            let (to, what) = args.split_once(',').unwrap_or((args, ""));
            if let Some(put) = self.expression(what, false) {
                let words: Vec<Word> = parse_seps(&format!("x {to}"), Shell::Ps, &mut self.values).into_iter().flat_map(|(_, w)| w.w.into_iter().skip(1)).collect();
                self.files.put(&words, &put);
            }
        } else if is_in(&["console", "system.console"], &low) {
            let shown = self.expression(args, false);
            self.found.extend(shown);
        } else if re!(TEXT_METHOD).is(&method) {
            hit = self.expression(args, false);
        } else {
            self.groups(args);
            let last = low.rsplit('.').next().unwrap_or("");
            self.rise(if is_in(&["string", "regex", "math", "datetime", "guid", "path", "int", "directory", "convert", "timespan"], last) { Level::Plain } else { Level::Unknown });
        }
        let (_, end, safe) = self.members(text, i);
        (if safe { None } else { hit.or_else(|| self.passed.take()) }, end)
    }

    /// The first secret an expression gives.
    fn expression(&mut self, text: &str, words: bool) -> Option<Hit> {
        self.deep += 1;
        if self.over() {
            return None;
        }
        let hit = self.expressed(text, words);
        if !self.over() {
            self.deep -= 1;
        }
        hit
    }

    fn expressed(&mut self, text: &str, words: bool) -> Option<Hit> {
        let mut text = if words { text.to_owned() } else { branches(text) };
        if let Some(m) = (!words).then(|| re!(r"(?i)\s*\$(?:null|true|false)\s+-[ic]?(?:eq|ne)\s").starts(&text)).flatten() {
            self.groups(cut(&text, m.end(), text.len()));
            return None;
        }
        let (mut hits, mut i, mut compare): (Vec<Hit>, usize, bool) = (vec![], 0, false);
        while let Some(c) = at(&text, i).filter(|_| !self.over()) {
            let mut hit = None;
            if c == '`' {
                i = two(&text, i);
                continue;
            }
            if matches!(c, '\'' | '"') {
                let end = quote_end(&text, i);
                let own = if c == '"' { self.string(inside(&text, i, end)) } else { None };
                let (_, to, safe) = self.members(&text, end);
                i = to;
                hit = if safe { None } else { own.or_else(|| self.passed.take()) };
            } else if c == '[' && !words {
                let end = close(&text, i);
                let kind = py::strip(inside(&text, i, end)).to_owned();
                if on(&text, end, "::") {
                    (hit, i) = self.fixed(&kind, &text, end);
                } else if is_in(&["bool", "void", "switch"], &kind.to_lowercase()) {
                    let behind = cut(&text, end, text.len());
                    let stop = re!(r",|\s-").search(behind).map_or(behind.len(), |m| m.start());
                    self.expression(cut(behind, 0, stop), false);
                    text = cut(behind, stop, behind.len()).to_owned();
                    i = 0;
                    continue;
                } else {
                    i = end;
                }
            } else if on(&text, i, "@{") {
                let end = close(&text, i + 1);
                for item in split(inside(&text, i + 1, end), &[";", "\n"]) {
                    if let Some((_, value)) = item.split_once('=').filter(|_| hit.is_none()) {
                        hit = self.statement(value);
                    }
                }
                let (_, to, safe) = self.members(&text, end);
                i = to;
                hit = hit.filter(|_| !safe);
            } else if c == '{' {
                i = close(&text, i);
            } else if c == '(' || on(&text, i, "$(") || on(&text, i, "@(") {
                let start = i + usize::from(c != '(');
                let end = close(&text, start);
                let inner = inside(&text, start, end);
                let (targets, value) = if c == '(' { assignment(inner) } else { (vec![], "") };
                let own = if let Some(one) = targets.first() {
                    self.assign(&targets, value);
                    self.name(one, "")
                } else {
                    self.output(inner)
                };
                let (names, to, safe) = self.members(&text, end);
                i = to;
                let own = own.or_else(|| (!names.is_empty() && !safe && self.look.name(&format!("$local:_{}", names.to_lowercase()))).then(|| Hit::new("name", format!("(...){names}"))));
                hit = if safe { None } else { own.or_else(|| self.passed.take()) };
            } else if let Some(m) = (c == '$').then(|| re!(TARGET).at(&text, i)).flatten() {
                let (names, to, safe) = self.members(&text, m.end());
                i = to;
                let passed = self.passed.take();
                hit = if safe { None } else { self.name(m.whole(), &names).or(passed) };
            } else {
                let m = if c == '-' && !words { re!(COMPARE).at(&text, i) } else { None };
                compare |= m.is_some() || c == '!' && !words;
                i = m.map_or_else(|| step(&text, i), |m| m.end());
            }
            hits.extend(hit);
        }
        let of_env = |h: &Hit| h.rule == "name" && ["$env:", "${env:"].iter().any(|s| h.text.to_lowercase().starts_with(s));
        if compare && hits.iter().all(of_env) { None } else { hits.into_iter().next() }
    }
}

/// `a ? b : c` -> `b , c`
fn branches(text: &str) -> String {
    match split(text, &[" ? "]).as_slice() {
        [_, two] => split(two, &[" : "]).join(" , "),
        _ => text.to_owned(),
    }
}

fn key(target: &str) -> String {
    let name = target.trim_matches(['$', '{', '}']).to_lowercase();
    re!("^(?:script|global|local|private|variable):").sub(&name, |_| String::new())
}

/// The names a statement sets, "+" among them when it adds, and the value.
fn assignment(text: &str) -> (Vec<String>, &str) {
    let (mut names, mut i, none) = (vec![], 0, (vec![], ""));
    loop {
        i = re!(r"\s*(?:\[[\w.,\[\]\s]+\]\s*)*").at(text, i).map_or(i, |m| m.end());
        let Some(m) = re!(TARGET).at(text, i) else { return none };
        names.push(m.whole().to_owned());
        i = m.end();
        while i < text.len() {
            if on(text, i, "[") {
                i = close(text, i);
            } else if let Some(m) = re!(r"\.\w+").at(text, i) {
                i = m.end();
            } else {
                break;
            }
        }
        if let Some(op) = re!(r"\s*(\+|-|\*|/|%|\?\?)?=(?!=)").at(text, i) {
            if op.get(1).is_some() {
                names.push("+".into());
            }
            return (names, cut(text, op.end(), text.len()));
        }
        let Some(comma) = re!(r"\s*,").at(text, i) else { return none };
        i = comma.end();
    }
}

/// The part without its `>`, and where each leads; `true`: it adds.
fn redirects(text: &str) -> (String, Vec<(String, bool)>) {
    let (mut kept, mut outs, mut i) = (String::new(), vec![], 0);
    let over = |i: usize| match at(text, i) {
        Some('`') => two(text, i),
        Some('\'' | '"') => quote_end(text, i),
        Some('(' | '[' | '{') => close(text, i),
        _ => step(text, i),
    };
    while let Some(c) = at(text, i) {
        if c != '>' {
            let end = over(i);
            kept += cut(text, i, end);
            i = end;
            continue;
        }
        let stream = re!(r"(?:^|\s)([\d*])$").search(&kept).map(|m| m.g(1).to_owned());
        if stream.is_some() {
            kept.pop();
        }
        let adds = on(text, i, ">>");
        i = re!(r">>?\s*").at(text, i).map_or(i + 1, |m| m.end());
        let start = i;
        while at(text, i).is_some_and(|c| !py::is_space(c) && !"|;>".contains(c)) {
            i = over(i);
        }
        if stream.is_none_or(|s| s == "1" || s == "*") {
            outs.push((cut(text, start, i).to_owned(), adds));
        }
    }
    (kept, outs)
}


