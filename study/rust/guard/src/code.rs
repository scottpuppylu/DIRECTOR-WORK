//! The text of a program on a line (`python -c`, `node -e`, a heredoc into `ruby`): which files it writes, as far as its letters say.
#[allow(unused_imports)]
use crate::host::*;
use crate::cmds::{bash_value, is_in, no_dups, simple_commands, top_segments, Names};
use crate::lex::{heredoc_end, matching_end, strip_heredocs};
use crate::paths::{arg_path, is_dir};
use crate::tables::*;
use crate::word::{Cmd, Shell, Word, command_name, first, from};
use rules::py::{self, at, cut, find, on};
use rules::re::{S, made};
use rules::{Match, Re, re};
use std::collections::{BTreeMap, BTreeSet};


/// A text given to a command behind `<<`; `open`: bash puts names into it.
#[derive(Clone, Debug)]
pub struct Body {
    pub text: String,
    pub open: bool,
}

/// The line cut at its own ends of commands (not at pipes), each piece with the texts given to it.
pub fn line_segments(line: &str, shell: Shell) -> Vec<(String, Vec<Body>)> {
    let bash = shell == Shell::Bash;
    let seps: &[&str] = if bash { &["&&", "||", ";", "\n", "&"] } else { &["&&", "||", ";", "\n"] };
    let esc = if bash { '\\' } else { '`' };
    let (mut out, mut bodies, mut pending): (Vec<(String, Vec<Body>)>, Vec<Body>, Vec<(String, bool, bool)>) = (vec![], vec![], vec![]);
    let (mut start, mut quote, mut depth, mut i): (_, Option<char>, _, _) = (0, None, 0usize, 0);
    while let Some(c) = at(line, i) {
        let wide = c.len_utf8();
        let two = wide + at(line, i + wide).map_or(1, char::len_utf8);
        if let Some(q) = quote {
            if c == esc && q == '"' {
                i += two;
            } else if c == q && on(line, i, if q == '"' { "\"\"" } else { "''" }) {
                i += 2;
            } else {
                if c == q {
                    quote = None;
                }
                i += wide;
            }
            continue;
        }
        if shell == Shell::Ps && (on(line, i, "@'") || on(line, i, "@\"")) && matches!(at(line, i + 2), Some('\n' | '\r')) {
            let end = find(line, &format!("\n{}@", cut(line, i + 1, i + 2)), i);
            let from = find(line, "\n", i).map_or(0, |n| n + 1);
            bodies.push(Body { text: cut(line, from, end.unwrap_or(line.len())).to_owned(), open: false });
            i = end.map_or(line.len(), |e| e + 3);
            continue;
        }
        if c == esc {
            i += two;
            continue;
        }
        if c == '`' && bash {
            i = matching_end(line, i);
            continue;
        }
        if matches!(c, '\'' | '"') {
            quote = Some(c);
            i += 1;
            continue;
        }
        if c == '(' {
            depth += 1;
        } else if c == ')' {
            depth = depth.saturating_sub(1);
        } else if bash && on(line, i, "<<") && !on(line, i, "<<<") && !cut(line, 0, i).ends_with('<') {
            if let Some(m) = re!(HEREDOC).at(line, i) {
                pending.push(((2..6).find_map(|k| m.get(k)).unwrap_or("").to_owned(), m.g(1) == "-", m.get(5).is_some()));
                i = m.end();
                continue;
            }
        }
        if c == '\n' && !pending.is_empty() {
            let mut here = i + 1;
            for (delim, tabs, open) in pending.drain(..) {
                let Some((last, behind)) = heredoc_end(line, here, &delim, tabs) else {
                    bodies.push(Body { text: cut(line, here, line.len()).to_owned(), open });
                    here = line.len();
                    break;
                };
                bodies.push(Body { text: cut(line, here, last).to_owned(), open });
                here = behind;
            }
            if depth == 0 {
                out.push((cut(line, start, i).to_owned(), std::mem::take(&mut bodies)));
                start = here;
            }
            i = here;
            continue;
        }
        let sep = seps.iter().find(|s| depth == 0 && on(line, i, s)).filter(|s| !(**s == "&" && (at(line, i + 1) == Some('>') || cut(line, 0, i).ends_with(['<', '>']))));
        if let Some(sep) = sep {
            out.push((cut(line, start, i).to_owned(), std::mem::take(&mut bodies)));
            start = i + sep.len();
            i = start;
            continue;
        }
        i += wide;
    }
    out.push((cut(line, start, line.len()).to_owned(), bodies));
    out
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Kind {
    Py,
    Js,
    Deno,
    Perl,
    Ruby,
    Php,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Py => "py",
            Kind::Js => "js",
            Kind::Deno => "deno",
            Kind::Perl => "perl",
            Kind::Ruby => "ruby",
            Kind::Php => "php",
        }
    }
    fn quotes(self) -> &'static str {
        if self == Kind::Py { "'\"" } else { "'\"`" }
    }
    fn is(self, some: &[Kind]) -> bool {
        some.contains(&self)
    }
    fn runs(self) -> &'static Re {
        match self {
            Kind::Py => re!(RUNS_PY),
            Kind::Js => re!(RUNS_JS),
            Kind::Deno => re!(RUNS_DENO),
            Kind::Perl => re!(RUNS_PERL),
            Kind::Ruby => re!(RUNS_RUBY),
            Kind::Php => re!(RUNS_PHP),
        }
    }
}

/// The language a command runs, and the words for it (behind `uv run` too).
pub fn interpreter(name: &str, rest: &[Word]) -> (Option<Kind>, Vec<Word>) {
    let (mut name, mut rest) = (name.to_owned(), rest.to_vec());
    if is_in(RUNNERS, &name) && first(&rest) == "run" {
        let mut k = 1;
        while let Some(w) = rest.get(k).filter(|w| w.starts_with('-')) {
            if *w == "--" {
                k += 1;
                break;
            }
            k += if is_in(RUNNER_VALUE_OPTS, w) { 2 } else { 1 };
        }
        let Some(head) = rest.get(k) else { return (None, rest) };
        (name, rest) = (command_name(head), from(&rest, k + 1).to_vec());
    }
    let kind = if re!("pyw?|pythonw?[0-9.]*|pypy[0-9.]*").is(&name) {
        Some(Kind::Py)
    } else if re!("node(?:js)?|bun").is(&name) {
        Some(Kind::Js)
    } else if name == "deno" {
        Some(Kind::Deno)
    } else if re!("perl[0-9.]*").is(&name) {
        Some(Kind::Perl)
    } else if re!("ruby[0-9.]*|jruby").is(&name) {
        Some(Kind::Ruby)
    } else if re!("php[0-9.]*").is(&name) {
        Some(Kind::Php)
    } else {
        None
    };
    (kind, rest)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum How {
    Code,
    Stdin,
    /// a file, or nothing to read here
    Else,
}

/// The letters of the short options: with code, with a value, with text glued on, with digits, ending the options.
fn short_opts(kind: Kind) -> (&'static str, &'static str, &'static str, &'static str, &'static str) {
    match kind {
        Kind::Py => ("c", "XW", "", "", "m"),
        Kind::Perl => ("eE", "", "IMmdDixF", "l0C", ""),
        Kind::Ruby => ("e", "rICE", "FxTKW", "0", ""),
        _ => ("rBRE", "dcz", "", "", "fF"),
    }
}

/// Where the program's text comes from, the texts, and the words behind them.
pub fn inline_code(kind: Kind, rest: &[Word]) -> (How, Vec<Word>, Vec<Word>) {
    let (mut words, mut told, mut from_file, mut k): (Vec<Word>, Vec<Word>, _, _) = (vec![], vec![], false, 0);
    while let Some(w) = rest.get(k) {
        match (!w.quoted).then(|| re!(REDIRECT_OP, S).full(w)).flatten() {
            None => words.push(w.clone()),
            Some(op) => {
                let mut value: Word = op.g(2).into();
                if value.is_empty() && k + 1 < rest.len() {
                    k += 1;
                    value = rest.get(k).cloned().unwrap_or_default();
                }
                if op.g(1) == "<<<" {
                    told.push(value);
                } else if op.g(1) == "<" {
                    from_file = true;
                }
            }
        }
        k += 1;
    }
    let (mut codes, mut k): (Vec<Word>, _) = (vec![], 0);
    let none = (How::Else, vec![], vec![]);
    if kind == Kind::Js {
        while let Some(w) = words.get(k).filter(|_| codes.is_empty()) {
            let glued = ["--eval=", "--print="].iter().find_map(|s| w.strip_prefix(s));
            if let Some(code) = words.get(k + 1).filter(|_| is_in(JS_CODE, w)) {
                codes.push(code.clone());
                k += 2;
            } else if let Some(code) = glued {
                codes.push(code.into());
                k += 1;
            } else if *w == "-" || !w.starts_with('-') {
                break;
            } else {
                k += if is_in(JS_VALUE, w) { 2 } else { 1 };
            }
        }
    } else if kind == Kind::Deno {
        if first(&words) != "eval" {
            return if first(&words) == "run" && crate::word::has(&words, "-") { (How::Stdin, vec![], vec![]) } else { none };
        }
        k = 1 + from(&words, 1).iter().take_while(|w| w.starts_with('-')).count();
        codes.extend(words.get(k).cloned());
        k += 1;
    } else {
        let (code_l, value_l, glued_l, digit_l, end_l) = short_opts(kind);
        while let Some(w) = words.get(k).filter(|_| codes.is_empty() || kind != Kind::Py) {
            if *w == "--" {
                k += 1;
                break;
            }
            if *w == "-" || !w.starts_with('-') {
                break;
            }
            if w.starts_with("--") {
                k += if is_in(long_value_opts(kind.name()), w) { 2 } else { 1 };
                continue;
            }
            let (mut j, mut step) = (1, 1);
            while let Some(c) = at(w, j) {
                let behind = cut(w, j + c.len_utf8(), w.len());
                if code_l.contains(c) {
                    if !behind.is_empty() {
                        codes.push(behind.into());
                    } else if let Some(next) = words.get(k + 1) {
                        codes.push(next.clone());
                        step = 2;
                    }
                    break;
                }
                if end_l.contains(c) {
                    return none;
                }
                if value_l.contains(c) {
                    step = if behind.is_empty() { 2 } else { 1 };
                    break;
                }
                if glued_l.contains(c) {
                    break;
                }
                j += c.len_utf8();
                if digit_l.contains(c) {
                    j += behind.chars().take_while(|d| d.is_ascii_hexdigit() || *d == 'x').count();
                }
            }
            k += step;
        }
    }
    if !codes.is_empty() {
        return (How::Code, codes, from(&words, k).to_vec());
    }
    if words.get(k).is_some_and(|w| *w != "-") {
        return none;
    }
    let behind = from(&words, k + 1).to_vec();
    if !told.is_empty() {
        return (How::Code, told, behind);
    }
    (if from_file { How::Else } else { How::Stdin }, vec![], behind)
}

// ---------------------------------------------------------------- the letters of a program

fn triple(text: &str, i: usize, kind: Kind) -> bool {
    kind == Kind::Py && (on(text, i, "'''") || on(text, i, "\"\"\""))
}

fn string_end(code: &str, i: usize, kind: Kind) -> usize {
    let q = cut(code, i, i + if triple(code, i, kind) { 3 } else { 1 });
    let mut j = i + q.len();
    while let Some(c) = at(code, j) {
        if c == '\\' {
            j += 1 + at(code, j + 1).map_or(1, char::len_utf8);
        } else if on(code, j, q) {
            return j + q.len();
        } else {
            j += c.len_utf8();
        }
    }
    code.len()
}

fn blank(out: &mut String, text: &str, keep_lines: bool) {
    for c in text.chars() {
        if c == '\n' && keep_lines { out.push('\n') } else { out.extend(std::iter::repeat_n(' ', c.len_utf8())) }
    }
}

/// The code without comments, and the same with the insides of its texts blank. Places are the same in both.
fn code_views(code: &str, kind: Kind) -> (String, String) {
    let (mut text, mut mask, mut i) = (String::new(), String::new(), 0);
    while let Some(c) = at(code, i) {
        if kind.quotes().contains(c) {
            let end = string_end(code, i, kind);
            let q = if triple(code, i, kind) { 3 } else { 1 };
            let inner = (i + q).min(code.len())..end.saturating_sub(q).max((i + q).min(code.len()));
            text += cut(code, i, end);
            mask += cut(code, i, inner.start);
            blank(&mut mask, cut(code, inner.start, inner.end), true);
            mask += cut(code, inner.end, end);
            i = end;
            continue;
        }
        let hash = c == '#' && kind.is(&[Kind::Py, Kind::Ruby, Kind::Perl, Kind::Php]);
        let strokes = on(code, i, "//") && kind.is(&[Kind::Js, Kind::Deno, Kind::Php]);
        if (hash || strokes) && (i == 0 || cut(code, 0, i).ends_with([' ', '\t', '\r', '\n', ';', '{'])) {
            let end = find(code, "\n", i).unwrap_or(code.len());
            blank(&mut text, cut(code, i, end), false);
            blank(&mut mask, cut(code, i, end), false);
            i = end;
            continue;
        }
        text.push(c);
        mask.push(c);
        i += c.len_utf8();
    }
    (text, mask)
}

/// The place of the bracket that closes what opens at `j`.
fn close_of(text: &str, j: usize, kind: Kind) -> usize {
    let (mut depth, mut i) = (0i32, j);
    while let Some(c) = at(text, i) {
        if kind.quotes().contains(c) {
            i = string_end(text, i, kind);
            continue;
        }
        if "([{".contains(c) {
            depth += 1;
        } else if ")]}".contains(c) {
            depth -= 1;
            if depth == 0 {
                return i;
            }
        }
        i += c.len_utf8();
    }
    text.len()
}

fn top_split(text: &str, sep: char, kind: Kind) -> Vec<&str> {
    let (mut parts, mut depth, mut start, mut i) = (vec![], 0i32, 0, 0);
    while let Some(c) = at(text, i) {
        if kind.quotes().contains(c) {
            i = string_end(text, i, kind);
            continue;
        }
        if "([{".contains(c) {
            depth += 1;
        } else if ")]}".contains(c) {
            depth -= 1;
        } else if depth == 0 && c == sep && !("/.".contains(sep) && at(text, i + 1) == Some(sep)) {
            parts.push(cut(text, start, i));
            start = i + 1;
        }
        i += c.len_utf8();
    }
    parts.push(cut(text, start, text.len()));
    parts
}

/// The text a literal stands for; None: it is none, or something is put into it.
fn literal(text: &str, kind: Kind) -> Option<String> {
    let text = py::strip(text);
    let start = if kind == Kind::Py { re!("(?i)[rbuf]{0,2}(?=['\"])").starts(text).map_or(0, |m| m.end()) } else { 0 };
    let quote = at(text, start).filter(|c| kind.quotes().contains(*c))?;
    if string_end(text, start, kind) != text.len() {
        return None;
    }
    let q = if triple(text, start, kind) { 3 } else { 1 };
    let (prefix, body) = (cut(text, 0, start).to_lowercase(), cut(text, start + q, text.len().saturating_sub(q)));
    let others = kind.is(&[Kind::Ruby, Kind::Perl, Kind::Php]);
    if prefix.contains('f') && body.contains('{')
        || quote == '`' && (others || body.contains("${"))
        || quote == '"' && (kind == Kind::Ruby && body.contains("#{") || kind.is(&[Kind::Perl, Kind::Php]) && re!(r"[$@][\w{]").has(body))
    {
        return None;
    }
    if prefix.contains('r') {
        return Some(body.to_owned());
    }
    let kept = |m: &Match| m.g(1).to_owned();
    Some(if quote == '\'' && others { re!(r"\\([\\'])").sub(body, kept) } else { re!("\\\\([\\\\'\"`])").sub(body, kept) })
}

type Env = BTreeMap<String, String>;

/// The names the code sets once, and only once, with what it sets them to.
fn code_names(text: &str, mask: &str, kind: Kind) -> Env {
    let ident = match kind {
        Kind::Perl | Kind::Php => r"\$[A-Za-z_]\w*",
        Kind::Js | Kind::Deno => r"[A-Za-z_$][\w$]*",
        _ => r"[A-Za-z_]\w*",
    };
    let (mut sets, mut other): (Env, BTreeSet<String>) = (Env::new(), BTreeSet::new());
    let Ok(setting) = made(&format!(r"(?:^|(?<=[;\n{{]))[ \t]*(?:(?:const|let|var|my|our|local)\s+)?({ident})[ \t]*=(?![=~>])"), 0) else { return sets };
    for m in setting.all(mask) {
        let (mut depth, mut i) = (0i32, m.end());
        while let Some(c) = at(text, i) {
            if kind.quotes().contains(c) {
                i = string_end(text, i, kind);
                continue;
            }
            if "([{".contains(c) {
                depth += 1;
            } else if ")]}".contains(c) {
                depth -= 1;
                if depth < 0 {
                    break;
                }
            } else if depth == 0 && (c == ';' || c == '\n' && !cut(text, 0, i).ends_with('\\')) {
                break;
            }
            i += c.len_utf8();
        }
        if sets.insert(m.g(1).to_owned(), cut(text, m.end(), i).to_owned()).is_some() {
            other.insert(m.g(1).to_owned());
        }
    }
    for pattern in OTHER_BINDINGS {
        let Ok(re) = made(pattern, 0) else { continue };
        for m in re.all(mask) {
            other.extend(re!(r"[$@]?[A-Za-z_$][\w$]*").all(m.g(1)).iter().map(|n| n.whole().to_owned()));
        }
    }
    let seen = re!(r"(?<![\w$.])([$@]?[A-Za-z_$][\w$]*)\s*=(?![=~>])").all(mask);
    sets.retain(|n, v| !other.contains(n) && seen.iter().filter(|m| m.g(1) == n).count() < 2 && !py::strip(v).is_empty());
    sets
}

/// A path, and whether all of it is known.
type Part = Option<(String, bool)>;

fn unwrapped(text: &str, kind: Kind) -> &str {
    let mut t = py::strip(text);
    while t.starts_with('(') && close_of(t, 0, kind) + 1 == t.len() {
        t = py::strip(cut(t, 1, t.len() - 1));
    }
    t
}

fn path_expr(text: &str, kind: Kind, depth: usize, env: &Env) -> Part {
    let t = unwrapped(text, kind);
    if t.is_empty() || depth > 8 {
        return None;
    }
    if let Some(value) = literal(t, kind) {
        return Some((value, true));
    }
    if re!(CODE_HOME).is(t) {
        return Some(("~".into(), true));
    }
    if let Some(value) = env.get(t) {
        return path_expr(value, kind, depth + 1, env);
    }
    let seps: &[char] = match kind {
        Kind::Perl | Kind::Php => &['+', '.'],
        Kind::Py => &['+', '/'],
        _ => &['+'],
    };
    for sep in seps {
        let parts = top_split(t, *sep, kind);
        if parts.len() > 1 && parts.iter().all(|p| !py::strip(p).is_empty()) {
            return join_parts(&parts, kind, depth, *sep == '/', env);
        }
    }
    if let Some(m) = re!(SAME_SUFFIX).search(t) {
        return path_expr(cut(t, 0, m.start()), kind, depth + 1, env);
    }
    if !t.ends_with(')') {
        return None;
    }
    let opener = t.match_indices('(').map(|(k, _)| k).find(|k| close_of(t, *k, kind) + 1 == t.len()).filter(|k| *k > 0)?;
    let (name, inner) = (py::strip(cut(t, 0, opener)), cut(t, opener + 1, t.len() - 1));
    let args: Vec<&str> = top_split(inner, ',', kind).into_iter().filter(|a| !py::strip(a).is_empty()).collect();
    let joins = re!(JOIN_CALLS).is(name);
    if (name.ends_with(".joinpath") || name.ends_with(".join")) && !joins {
        let owner = name.rsplit_once('.').map_or(name, |(o, _)| o);
        return join_parts(&[&[owner], args.as_slice()].concat(), kind, depth, true, env);
    }
    let one = args.first()?;
    if joins {
        return join_parts(&args, kind, depth, true, env);
    }
    if re!(SAME_CALLS).is(name) { path_expr(one, kind, depth + 1, env) } else { None }
}

fn path_receiver(rec: &str, kind: Kind, env: &Env, depth: usize) -> bool {
    let t = unwrapped(rec, kind);
    if let Some(value) = env.get(t).filter(|_| depth < 8) {
        return path_receiver(value, kind, env, depth + 1);
    }
    let parts = top_split(t, '/', kind);
    if let (Some(one), true) = (parts.first(), parts.len() > 1) {
        return path_receiver(one, kind, env, depth + 1);
    }
    if re!(PATH_RECEIVER).starts(t).is_none() {
        return false;
    }
    let (mut level, mut fine) = (0i32, true);
    for m in re!(r"[()\[\]{}]|\.\s*([A-Za-z_]\w*)").all(&code_views(t, kind).1) {
        match m.whole() {
            "(" | "[" | "{" => level += 1,
            ")" | "]" | "}" => level -= 1,
            _ if level == 0 => fine &= is_in(PATH_STEPS, m.g(1)),
            _ => {}
        }
    }
    fine
}

fn join_parts(parts: &[&str], kind: Kind, depth: usize, stroke: bool, env: &Env) -> Part {
    let got: Vec<Part> = parts.iter().map(|p| path_expr(p, kind, depth + 1, env)).collect();
    if got.iter().all(Option::is_none) {
        return None;
    }
    let mut out = String::new();
    for g in &got {
        let x = g.as_ref().map_or("_computed_", |g| g.0.as_str());
        if !stroke {
            out += x;
        } else if out.is_empty() || re!(r"~|[A-Za-z]:[\\/]").starts(x).is_some() || kind == Kind::Py && x.starts_with(['/', '\\']) {
            x.clone_into(&mut out);
        } else {
            out = format!("{}/{}", out.trim_end_matches(['/', '\\']), x.trim_start_matches(['/', '\\']));
        }
    }
    Some((out, got.iter().all(|g| g.as_ref().is_some_and(|g| g.1))))
}

type Call = (Vec<String>, BTreeMap<String, String>);

/// The arguments of the call whose name ends at `i`.
fn call_args(text: &str, i: usize, kind: Kind) -> Option<Call> {
    let j = i + cut(text, i, text.len()).len() - cut(text, i, text.len()).trim_start_matches([' ', '\t']).len();
    let inner = if on(text, j, "(") {
        cut(text, j + 1, close_of(text, j, kind))
    } else if kind.is(&[Kind::Ruby, Kind::Perl]) && i < j && re!(r#"['"$:@\w]"#).at(text, j).is_some() {
        let mut k = j;
        while let Some(c) = at(text, k) {
            if kind.quotes().contains(c) {
                k = string_end(text, k, kind);
            } else if re!(STATEMENT_END).at(text, k).is_some() {
                break;
            } else {
                k += c.len_utf8();
            }
        }
        cut(text, j, k)
    } else {
        return None;
    };
    let (mut args, mut named) = (vec![], BTreeMap::new());
    for part in top_split(inner, ',', kind) {
        let part = py::strip(part);
        let key = if kind.is(&[Kind::Py, Kind::Ruby]) { re!(r"([A-Za-z_]\w*)\s*(?:=(?![=>])|:(?!:))\s*").starts(part) } else { None };
        if let Some(m) = key {
            named.insert(m.g(1).to_owned(), cut(part, m.end(), part.len()).to_owned());
        } else if !part.is_empty() {
            args.push(part.to_owned());
        }
    }
    Some((args, named))
}

/// What stands before the `.` of a call.
fn receiver(mask: &str, text: &str, k: usize) -> String {
    let mut j = k;
    while let Some(c) = cut(mask, 0, j).chars().next_back() {
        if ")]}".contains(c) {
            let mut depth = 0i32;
            let mut to = 0;
            for (n, d) in cut(mask, 0, j).char_indices().rev() {
                depth += i32::from(")]}".contains(d)) - i32::from("([{".contains(d));
                if depth == 0 {
                    to = n;
                    break;
                }
            }
            j = to;
        } else if "'\"`".contains(c) {
            j = cut(mask, 0, j - 1).rfind(c).unwrap_or(0);
        } else if py::is_alnum(c) || "_$.".contains(c) {
            j -= c.len_utf8();
        } else {
            break;
        }
    }
    py::strip(cut(text, j, k)).to_owned()
}

fn writes_mode(mode: Option<&str>, text: &str, kind: Kind) -> bool {
    let Some(mode) = mode else { return false };
    if let Some(value) = literal(mode, kind) {
        let head = value.split(':').next().unwrap_or("");
        return if kind == Kind::Php { re!("[wax+c]") } else { re!("[wax+]") }.has(head);
    }
    re!(WRITE_FLAGS).has(mode) || re!(r"\s*[A-Za-z_$][\w$]*\s*").is(mode) && re!(MODE_LITERAL).has(text)
}

#[derive(Default, Debug)]
struct Writes {
    exact: Vec<String>,
    partial: Vec<String>,
    unknown: bool,
}

impl Writes {
    fn put(&mut self, expr: Option<&str>, kind: Kind, env: &Env) -> Part {
        let got = expr.filter(|e| !e.is_empty()).and_then(|e| path_expr(e, kind, 0, env));
        match &got {
            None => self.unknown = true,
            Some((p, true)) => self.exact.push(p.clone()),
            Some((p, false)) => self.partial.push(p.clone()),
        }
        got
    }
}

fn code_writes(code: &str, kind: Kind, folder: Option<&str>) -> Writes {
    let (text, mask) = code_views(code, kind);
    let (mut out, env) = (Writes::default(), code_names(&text, &mask, kind));
    for (kinds, call, what, need) in CODE_WRITES {
        if !is_in(kinds, kind.name()) || !need.is_empty() && !made(need, 0).is_ok_and(|n| n.has(&text)) {
            continue;
        }
        let Ok(call) = made(call, 0) else { continue };
        for m in call.all(&mask) {
            let Some((args, named)) = call_args(&text, m.end(), kind) else { continue };
            let (one, two) = (args.first().map(String::as_str), args.get(1).map(String::as_str));
            let key = |k: &str| named.get(k).map(String::as_str);
            match what {
                What::Open => {
                    if writes_mode(key("mode").or(key("flags")).or(key("flag")).or(two), &text, kind) {
                        out.put(key("file").or(one), kind, &env);
                    }
                }
                What::PerlOpen => {
                    let mode = two.unwrap_or("");
                    let value = literal(mode, kind);
                    let shown = value.clone().unwrap_or_else(|| mode.trim_start_matches(['"', '\'']).to_owned());
                    let Some(w) = re!(r"\s*(?:\+?>|\+<)").starts(&shown).filter(|_| !mode.contains('|')) else { continue };
                    if let Some(file) = args.get(2) {
                        out.put(Some(file), kind, &env);
                    } else if value.is_some() {
                        out.exact.push(py::strip(cut(&shown, w.end(), shown.len()).trim_start_matches('>')).to_owned());
                    } else {
                        out.unknown = true;
                    }
                }
                What::Copy => {
                    let (Some(from), Some(to)) = (one, two) else { continue };
                    let (dest, src) = (out.put(Some(to), kind, &env), path_expr(from, kind, 0, &env));
                    if let (Some(d), Some(s)) = (dest, src) {
                        if d.0.ends_with(['/', '\\']) || is_dir(&arg_path(&d.0, folder)) {
                            let joined = format!("{}/{}", d.0.trim_end_matches(['/', '\\']), crate::paths::name_of(s.0.trim_end_matches(['/', '\\'])));
                            if d.1 && s.1 { out.exact.push(joined) } else { out.partial.push(joined) }
                        }
                    }
                }
                What::Itself | What::PathSelfAnd0 | What::PathOpen => {
                    let rec = receiver(&mask, &text, m.start());
                    if rec.is_empty() || re!(MODULE_RECEIVER).is(&rec) || !matches!(what, What::Itself) && !path_receiver(&rec, kind, &env, 0) {
                        continue;
                    }
                    if matches!(what, What::PathOpen) && !writes_mode(key("mode").or(one), &text, kind) {
                        continue;
                    }
                    out.put(Some(&rec), kind, &env);
                    if let (What::PathSelfAnd0, Some(to)) = (what, one) {
                        out.put(Some(to), kind, &env);
                    }
                }
                What::All => args.iter().for_each(|a| {
                    out.put(Some(a), kind, &env);
                }),
                What::At(places) => places.iter().filter_map(|k| args.get(*k)).for_each(|a| {
                    out.put(Some(a), kind, &env);
                }),
            }
        }
    }
    out
}

/// A text with blanks or letters that paths rarely have: a sentence, unless a folder above or the home folder holds the folder it names.
fn sentence(text: &str, folder: Option<&str>) -> bool {
    let text = text.replace('\\', "/");
    if re!(r"[A-Za-z0-9_./:~$%{}()@+-]*").is(&text) {
        return false;
    }
    let here = folder.map_or_else(crate::paths::cwd, str::to_owned);
    let Some((up, _)) = text.rsplit_once('/') else { return !crate::paths::exists(&crate::paths::join(&here, &text)) };
    let (up, home) = (up.trim_start_matches("./"), crate::world::home_dir());
    let mut above = crate::host::Path::new(&here).ancestors().chain(crate::host::Path::new(&home).ancestors());
    !is_dir(up) && !above.any(|a| a.join(up.trim_start_matches('/')).is_dir())
}

/// Every text of the code that could be a path: for code that writes to a path it works out. What is handed to `write()` or `print()` as
/// it is stands in the file, it does not name it.
fn code_guesses(code: &str, kind: Kind, folder: Option<&str>) -> Vec<String> {
    let (text, _) = code_views(code, kind);
    let (mut out, mut i) = (vec![], 0);
    while let Some(c) = at(&text, i) {
        if !kind.quotes().contains(c) {
            i += c.len_utf8();
            continue;
        }
        let end = string_end(&text, i, kind);
        let q = if triple(&text, i, kind) { 3 } else { 1 };
        let body = cut(&text, i + q, end.saturating_sub(q));
        let content = || re!(r"(?:\.(?:write|write_text|writelines)|(?<![\w.])print)\s*\(\s*[rRbBfFuU]{0,2}\Z").has(cut(&text, i.saturating_sub(40), i));
        if !body.is_empty() && !body.contains('\n') && !body.contains("://") && !content() && !sentence(body, folder) {
            out.push(body.to_owned());
        }
        i = end;
    }
    if kind == Kind::Py {
        for m in re!("(?:'[^'\\n]*'|\"[^\"\\n]*\")(?:\\s*/\\s*(?:'[^'\\n]*'|\"[^\"\\n]*\"))+").all(&text) {
            out.push(re!("'([^'\\n]*)'|\"([^\"\\n]*)\"").all(m.whole()).iter().map(|p| p.first_group().unwrap_or("")).collect::<Vec<_>>().join("/"));
        }
    }
    for m in re!(r"(?<![\w$.])(?:(?:pathlib\.)?(?:Pure\w*)?Path|os\.path\.join|path\.(?:join|resolve)|File\.join|Pathname\.new)\s*\(").all(&text) {
        out.extend(path_expr(cut(&text, m.start(), close_of(&text, m.end() - 1, kind) + 1), kind, 0, &Env::new()).map(|g| g.0));
    }
    out
}

/// What a line's programs write: the paths known, the paths guessed, and why some could not be seen.
#[derive(Default, Debug)]
pub struct Inline {
    pub exact: Vec<String>,
    pub guessed: Vec<String>,
    pub unseen: Vec<&'static str>,
}

/// Every program text on the line, with its words, in the order found.
pub fn programs(line: &str, shell: Shell, cmds: &[Cmd]) -> Vec<(Kind, String, Vec<String>)> {
    let plain = |t: &str| if shell == Shell::Bash { t.replace("'\\''", "'").replace("\\\"", "\"") } else { t.replace("`\"", "\"") };
    let (mut out, mut stdin, mut dynamic): (Vec<_>, Vec<(Kind, Vec<String>)>, Vec<(Kind, Vec<String>)>) = (vec![], vec![], vec![]);
    let add = |to: &mut Vec<(Kind, Vec<String>)>, kind: Kind, args: &[String]| match to.iter_mut().find(|x| x.0 == kind) {
        Some(x) => x.1.extend_from_slice(args),
        None => to.push((kind, args.to_vec())),
    };
    for c in cmds {
        let (Some(kind), words) = interpreter(&c.name, &c.rest) else { continue };
        let (how, codes, args) = inline_code(kind, &words);
        let args: Vec<String> = args.iter().flat_map(Word::texts).map(|w| w.s).collect();
        for alt in codes.iter().flat_map(Word::texts) {
            out.push((kind, alt.s, args.clone()));
        }
        if how == How::Stdin {
            add(&mut stdin, kind, &args);
        }
        if codes.iter().any(|c| c.dynamic) {
            add(&mut dynamic, kind, &args);
        }
    }
    if !stdin.is_empty() {
        let mut values = Names::new();
        for (text, bodies) in line_segments(line, shell) {
            let bodies: Vec<String> = bodies
                .into_iter()
                .map(|b| if b.open { re!(BASH_INNER_VAR).sub(&b.text, |m| values.get(m.first_group().unwrap_or("")).cloned().flatten().filter(|v| !v.is_empty()).unwrap_or_else(|| m.whole().to_owned())) } else { b.text })
                .collect();
            if shell == Shell::Bash {
                for (_, piece) in top_segments(&text, shell) {
                    if let Some(m) = re!(BASH_ASSIGN, S).full(piece) {
                        let value = bash_value(m.g(2), &values);
                        values.insert(m.g(1).to_owned(), value);
                    } else if let Some(m) = re!(r"\s*(?:(?:export|readonly|local|declare)\s+(?:-\w+\s+)*)?([A-Za-z_]\w*)=").starts(piece) {
                        values.insert(m.g(1).to_owned(), None);
                    }
                }
            }
            let inner = if shell == Shell::Bash { strip_heredocs(&text) } else { text.clone() };
            let parts = simple_commands(&no_dups(&inner), shell);
            let kinds: BTreeSet<Kind> = parts.iter().filter_map(|c| interpreter(&c.name, &c.rest).0).filter(|k| stdin.iter().any(|s| s.0 == *k)).collect();
            let words: Vec<String> = parts.iter().flat_map(|c| c.rest.iter()).filter(|w| w.contains('(')).flat_map(Word::texts).map(|w| w.s).collect();
            for kind in kinds {
                let args = stdin.iter().find(|s| s.0 == kind).map(|s| s.1.clone()).unwrap_or_default();
                for code in bodies.iter().chain(&words).cloned().chain([plain(&text)]) {
                    out.push((kind, code, args.clone()));
                }
            }
        }
    }
    for (kind, args) in dynamic {
        out.push((kind, plain(line), args));
    }
    out
}

pub fn inline_writes(line: &str, shell: Shell, cmds: &[Cmd], folder: Option<&str>) -> Inline {
    let (mut out, mut counted) = (Inline::default(), BTreeSet::new());
    for (kind, code, args) in programs(line, shell, cmds) {
        let found = code_writes(&code, kind, folder);
        let loose = found.unknown || !found.partial.is_empty();
        for (what, hit) in [("run", kind.runs().has(&code_views(&code, kind).1)), ("path", loose)] {
            if hit && counted.insert((what, kind, code.clone())) {
                out.unseen.push(what);
            }
        }
        out.exact.extend(found.exact);
        out.guessed.extend(found.partial);
        if loose {
            out.guessed.extend(code_guesses(&code, kind, folder));
            out.guessed.extend(args.into_iter().filter(|a| !a.starts_with('-')));
        }
    }
    out.exact.retain(|p| !p.is_empty());
    out.guessed.retain(|p| !p.is_empty());
    out
}

