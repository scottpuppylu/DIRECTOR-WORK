//! bash: does this line print a secret? Pipes, redirects, names and `$( )` are followed far enough to say where a text goes.
use crate::cmds::{found_commands, is_in, run_scripts, simple_commands, strip_wrappers};
use crate::lex::{ansi_c, matching_end, parse_seps, parse_top, strip_heredocs};
use crate::ps_shown::ps_shown;
use crate::traced::{Files, Hit, How, Look, MOVERS, shows_file, shows_nothing};
use crate::tables::{CD_WORDS, COPY_VERBS};
use crate::word::{Args, Shell, Values, Word, command_name};
use rules::py::{self, at, cut, find, on};
use rules::re;
use std::collections::BTreeMap;

fn blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}

/// Behind what stands at `i`: one letter, or a whole text, name, `$( )`, block.
fn skip(text: &str, i: usize) -> usize {
    skip_deep(text, i, 0)
}

fn skip_deep(text: &str, mut i: usize, deep: usize) -> usize {
    let Some(c) = at(text, i) else { return i + 1 };
    let wide = i + c.len_utf8();
    if deep > 200 {
        return wide;
    }
    let start = i == 0 || cut(text, 0, i).ends_with(|p: char| blank(p) || ";&|(".contains(p));
    if c == '\\' {
        return wide + at(text, wide).map_or(1, char::len_utf8);
    }
    if c == '\'' {
        return find(text, "'", i + 1).map_or(text.len(), |e| e + 1);
    }
    if on(text, i, "$'") {
        return ansi_c(text, i).1;
    }
    if c == '"' {
        i += 1;
        while let Some(c) = at(text, i).filter(|c| *c != '"') {
            i = if matches!(c, '\\' | '`') || on(text, i, "$(") { skip_deep(text, i, deep + 1) } else { i + c.len_utf8() };
        }
        return i + 1;
    }
    if c == '`' {
        return matching_end(text, i);
    }
    if on(text, i, "${") {
        return find(text, "}", i).map_or(text.len(), |e| e + 1);
    }
    if c == '#' && start {
        return find(text, "\n", i).unwrap_or(text.len());
    }
    if c == '(' || on(text, i, "$(") || on(text, i, "<(") || on(text, i, ">(") {
        i += if c == '(' { 1 } else { 2 };
        while at(text, i).is_some_and(|c| c != ')') {
            i = skip_deep(text, i, deep + 1);
        }
        return i + 1;
    }
    if c == '{' && start && at(text, i + 1).is_some_and(blank) {
        i += 1;
        while at(text, i).is_some_and(|c| !(c == '}' && cut(text, 0, i).ends_with(|p: char| blank(p) || p == ';'))) {
            i = skip_deep(text, i, deep + 1);
        }
        return i + 1;
    }
    wide
}

fn split<'t>(text: &'t str, seps: &[&str]) -> Vec<&'t str> {
    let (mut out, mut start, mut i) = (vec![], 0, 0);
    while i < text.len() {
        let sep = seps.iter().find(|s| on(text, i, s)).copied();
        let after = cut(text, 0, i).ends_with('>');
        match sep {
            Some(s) if after && matches!(s, "&" | "|") || on(text, i, "&>") || s == "|" && on(text, i, "||") => i += if s == "|" && !after { 2 } else { 1 },
            Some(s) => {
                out.push(cut(text, start, i));
                i += s.len();
                start = i;
            }
            None => i = skip(text, i),
        }
    }
    out.push(cut(text, start, text.len()));
    out
}

/// The texts of `$( )`, back quotes and `<( )`.
fn inner_texts(text: &str) -> Vec<&str> {
    let (mut out, mut i, mut quoted) = (vec![], 0, false);
    while let Some(c) = at(text, i) {
        if c == '"' {
            quoted = !quoted;
            i += 1;
            continue;
        }
        let end = if quoted && "'#(<{".contains(c) { i + 1 } else { skip(text, i) };
        if c == '`' || on(text, i, "$(") && !on(text, i, "$((") || on(text, i, "<(") && !quoted {
            out.push(cut(text, i + if c == '`' { 1 } else { 2 }, end.saturating_sub(1)));
        }
        i = end;
    }
    out
}

/// The names used outside single quotes.
fn names_used(text: &str) -> Vec<String> {
    let text = re!("'[^']*'").sub(text, |_| String::new());
    re!(r"\$\{?(\w+)").all(&text).iter().map(|m| m.g(1).to_owned()).collect()
}

pub struct ShShown<'a> {
    look: Option<&'a Look>,
    files: &'a mut Files,
    values: Values,
    known: BTreeMap<String, Option<Hit>>,
    steps: usize,
    deep: usize,
}

/// What a line shows, and whether some of it went into a file; None: it could not be followed to its end.
pub fn sh_shown(line: &str, look: &Look, files: &mut Files) -> Option<(Vec<Hit>, bool)> {
    let mut x = ShShown::new(Some(look), files, 0);
    let hits = x.output(&strip_heredocs(line));
    if x.over() { None } else { Some((hits, files.sunk)) }
}

fn back(hit: Option<Hit>) -> Option<Hit> {
    hit.map(|h| h.how(How::File))
}

fn unread(hit: Option<Hit>) -> Option<Hit> {
    hit.filter(|h| h.how != How::File)
}

impl<'a> ShShown<'a> {
    pub fn new(look: Option<&'a Look>, files: &'a mut Files, deep: usize) -> ShShown<'a> {
        ShShown { look, files, values: Values::new(), known: BTreeMap::new(), steps: 0, deep }
    }

    fn over(&self) -> bool {
        self.steps > 2000 || self.deep > 120
    }

    fn output(&mut self, text: &str) -> Vec<Hit> {
        self.deep += 1;
        if self.over() {
            return vec![];
        }
        let (mut hits, statements) = (vec![], split(text, &[";", "\n", "&&", "||", "&"]));
        for (k, s) in statements.iter().enumerate() {
            let mut s = (*s).to_owned();
            if re!(r"\s*while\s(?:\s*\w+=\S*)*\s*read\b").starts(&s).is_some() {
                let fed = statements.iter().skip(k).find_map(|s| re!(r"\s*done\s*(<\s*[^\s<(]\S*)").starts(s));
                s += &fed.map(|m| m.g(1).to_owned()).unwrap_or_default();
            }
            hits.extend(self.pipeline(&s));
        }
        if !self.over() {
            self.deep -= 1;
        }
        hits
    }

    fn first(&mut self, text: &str) -> Option<Hit> {
        self.output(text).into_iter().next()
    }

    fn pipeline(&mut self, text: &str) -> Option<Hit> {
        self.steps += 1;
        if self.over() {
            return None;
        }
        split(text, &["|&", "|"]).into_iter().fold(None, |carried, part| self.part(part, carried))
    }

    fn part(&mut self, text: &str, mut carried: Option<Hit>) -> Option<Hit> {
        let (mut outs, mut kept, mut i): (Vec<(String, bool)>, String, usize) = (vec![], String::new(), 0);
        while let Some(c) = at(text, i) {
            let starts = "<>&".contains(c) || c.is_numeric() && (i == 0 || cut(text, 0, i).ends_with([' ', '\t']));
            let m = if starts { re!(r"(\d*|&)(<<<|>>|>\||>&|<>|>|<)").at(text, i) } else { None };
            let Some(m) = m.filter(|m| !(m.g(2) == "<" && on(text, i, "<("))) else {
                let end = skip(text, i);
                kept += cut(text, i, end);
                i = end;
                continue;
            };
            i = m.end();
            while matches!(at(text, i), Some(' ' | '\t')) {
                i += 1;
            }
            let start = i;
            while at(text, i).is_some_and(|c| !blank(c) && !";|&<>".contains(c)) || i == start && (on(text, i, ">(") || on(text, i, "<(")) {
                i = skip(text, i);
            }
            let raw = cut(text, start, i).trim_start_matches(['<', '>']);
            kept.push(' ');
            match m.g(2) {
                "<<<" => carried = self.word_hit(raw).or(carried),
                "<" | "<>" => {
                    let words: Vec<Word> = parse_seps(&format!("x {raw}"), Shell::Bash, &mut self.values.clone()).into_iter().flat_map(|(_, w)| w.w.into_iter().skip(1)).flat_map(|w| w.texts()).collect();
                    carried = back(self.files.get(&words)).or(carried);
                }
                op if matches!(m.g(1), "" | "1" | "&") => outs.push((raw.to_owned(), op == ">>")),
                _ => {}
            }
        }
        let from = re!(r"\s*(?:(?:if|then|else|elif|do|while|until|!|time)(?=\s)\s*)*").starts(&kept).map_or(0, |m| m.end());
        let kept = py::strip(cut(&kept, from, kept.len()));
        if let Some(each) = re!(r"(?s)for\s+(\w+)\s+in\b(.*)").starts(kept) {
            let hit = self.word_hit(each.g(2));
            self.known.insert(each.g(1).to_owned(), hit);
            return None;
        }
        let mut hit = if kept.starts_with(['(', '{']) && skip(kept, 0) >= kept.len() && !on(kept, 1, "(") {
            let cwd = self.files.cwd.clone();
            let hit = self.first(cut(kept, 1, kept.len() - 1));
            if kept.starts_with('(') {
                self.files.cwd = cwd;
            }
            hit
        } else if kept.is_empty() {
            carried
        } else {
            self.command(kept, carried)
        };
        for (raw, adds) in outs {
            let had = hit.is_some();
            let left = self.files.sink(hit.filter(|h| h.how != How::Ran), &raw, &self.values, Shell::Bash, adds || had);
            self.files.sunk |= had && left.is_none();
            hit = left;
        }
        hit
    }

    fn known_hit(&self, text: &str) -> Option<Hit> {
        names_used(text).iter().find_map(|n| self.known.get(n).cloned().flatten())
    }

    fn inner_hit(&mut self, text: &str) -> Option<Hit> {
        let mut first = None;
        for s in inner_texts(text) {
            if first.is_none() {
                first = self.first(s);
            }
        }
        first
    }

    fn word_hit(&mut self, text: &str) -> Option<Hit> {
        let hit = self.inner_hit(text).or_else(|| self.known_hit(text)).or_else(|| {
            let look = self.look?;
            let all = parse_seps(&format!("echo {text}"), Shell::Bash, &mut self.values.clone());
            all.into_iter().filter(|(_, w)| w.w.first().is_some_and(|h| *h == "echo")).find_map(|(_, w)| look.bash("echo", &w.w.get(1..).unwrap_or(&[]).into()))
        });
        back(hit)
    }

    fn command(&mut self, text: &str, carried: Option<Hit>) -> Option<Hit> {
        let (mut plain, mut i) = (String::new(), 0);
        while i < text.len() {
            let end = skip(text, i);
            plain += if on(text, i, "<(") { "/dev/fd/9" } else { cut(text, i, end) };
            i = end;
        }
        let words = parse_top(&plain, Shell::Bash, &mut self.values).pop()?.1.w;
        let (args, wrappers) = strip_wrappers(&words, Shell::Bash);
        let head = args.first().map(|h| command_name(h)).filter(|h| !is_in(&["export", "local", "readonly", "declare", "typeset"], h));
        let Some(name) = head else {
            let sets: Vec<String> = words.iter().filter_map(|w| re!(r"(?s)(\w+)\+?=").starts(w).map(|m| m.g(1).to_owned())).collect();
            let hit = if sets.is_empty() { None } else { self.word_hit(text) };
            self.known.extend(sets.into_iter().map(|n| (n, hit.clone())));
            return None;
        };
        let (n, rest) = (name.as_str(), Args::from(args.get(1..).unwrap_or(&[])));
        let given = if text.contains(['$', '`']) || text.contains("<(") { self.inner_hit(text).or_else(|| self.known_hit(text)) } else { None };
        if is_in(CD_WORDS, n) {
            self.files.moved(&rest);
            return None;
        }
        if n == "read" {
            let hit = back(carried);
            self.known.extend(rest.iter().filter(|w| !w.starts_with('-')).map(|w| (w.s.clone(), hit.clone())));
            return None;
        }
        if n == "find" {
            return found_commands(&rest).iter().find_map(|c| self.look.and_then(|l| l.bash(&c.name, &c.rest)).or_else(|| self.files.shown(&c.name, &c.rest))).map(|h| h.how(How::Name));
        }
        if let Some(hit) = self.look.and_then(|l| l.bash(n, &rest)) {
            return Some(hit);
        }
        let scripts = run_scripts(n, &rest);
        if !scripts.is_empty() {
            let mut first = None;
            for (s, sh) in scripts {
                let hit = self.inner(&s, sh);
                first = first.or(hit);
            }
            return first;
        }
        if is_in(COPY_VERBS, n) || is_in(MOVERS, n) {
            self.files.copied(self.look, n, &rest);
            return None;
        }
        if n == "tee" {
            let to: Vec<Word> = rest.iter().filter(|w| !w.starts_with('-')).cloned().collect();
            match &carried {
                Some(hit) => self.files.put(&to, hit),
                None => self.files.written(&to, rest.iter().any(|w| re!(r"-\w*a\w*|--append").is(w))),
            }
            return carried;
        }
        if is_in(&["echo", "echo.", "printf", "print", "say"], n) {
            let from = given.or_else(|| carried.clone().filter(|_| wrappers.iter().any(|w| w == "xargs")));
            return back(from).or(unread(carried));
        }
        if shows_file(n) && !shows_nothing(n, &rest) {
            return back(self.files.shown(n, &rest)).or(carried).or_else(|| back(given.filter(|_| text.contains("<("))));
        }
        unread(carried).map(|h| h.how(How::Ran))
    }

    pub fn inner(&mut self, script: &str, shell: Shell) -> Option<Hit> {
        match shell {
            Shell::Ps => ps_shown(script, self.look?, self.files, self.deep + 1)?.into_iter().next().map(|h| h.how(How::Name)),
            Shell::Bash => self.first(script),
            Shell::Cmd => back(simple_commands(script, shell).iter().find_map(|c| self.look.and_then(|l| l.bash(&c.name, &c.rest)).or_else(|| self.files.shown(&c.name, &c.rest)))),
        }
    }
}
