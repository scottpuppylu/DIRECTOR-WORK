//! From the words of a line to the commands that run: wrappers taken off, `bash -c`, `find -exec`, aliases, names set on the line.
use crate::code::line_segments;
use crate::lex::{matching_end, parse, parse_seps, ps_comment_end, ps_here_end, strip_heredocs};
use crate::tables::*;
use crate::word::{Args, Cmd, Shared, Shell, Values, Word, command_name, first, from, has, has_any, join, nth, words_of};
use rules::py::{self, at, cut, find, on};
use rules::re;
use rules::re::{I, S};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

pub fn is_in(set: &[&str], one: &str) -> bool {
    set.contains(&one)
}

/// The command behind `sudo`, `env X=1`, `if`, `time` ..., and the wrappers that were there.
pub fn strip_wrappers(args: &[Word], shell: Shell) -> (Vec<Word>, Vec<String>) {
    let (mut args, mut seen) = (args.to_vec(), vec![]);
    while let Some(head) = args.first() {
        let low = head.to_lowercase();
        if re!(r"\w+=.*", S).is(head) || shell != Shell::Cmd && is_in(KEYWORD_HEADS, &low) {
            args.remove(0);
            continue;
        }
        if !is_in(WRAPPERS, &low) {
            break;
        }
        let (mut rest, opts) = (from(&args, 1).to_vec(), wrapper_value_opts(&low));
        if low == "command" && is_in(&["-v", "-V"], first(&rest)) {
            seen.push(low);
            return (vec![], seen);
        }
        while let Some(w) = rest.first().filter(|w| w.is_flag()).cloned() {
            if w == "--" {
                rest.remove(0);
                break;
            }
            if low == "env" && (w == "-S" || w == "--split-string") {
                rest = [words_of(nth(&rest, 1)), from(&rest, 2).to_vec()].concat();
                break;
            }
            rest = from(&rest, if is_in(opts, &w) { 2 } else { 1 }).to_vec();
        }
        if low == "env" {
            while rest.first().is_some_and(|w| re!(r"\w+=.*", S).is(w)) {
                rest.remove(0);
            }
            if rest.is_empty() {
                break;
            }
        }
        if low == "timeout" && !rest.is_empty() {
            rest.remove(0);
        }
        seen.push(low);
        args = rest;
    }
    (args, seen)
}

/// The one of `names` a parameter of PowerShell means, and the value written to it with `:`.
pub fn ps_param(word: &str, names: &[&'static str]) -> (Option<&'static str>, Option<String>) {
    let text = cut(word, 1, word.len());
    let (key, value) = text.split_once(':').map_or((text, None), |(k, v)| (k, Some(v.to_owned())));
    let key = key.to_lowercase();
    let found: Vec<&'static str> = names.iter().copied().filter(|n| n.starts_with(&key)).collect();
    (names.iter().copied().find(|n| *n == key).or(if found.len() == 1 { found.first().copied() } else { None }), value)
}

const ITEM_PATH: &[&str] = &["path", "literalpath", "lp", "pspath"];
const ITEM_FILTER: &[&str] = &["filter", "include"];
const ITEM_OPTS: &[&str] = &["path", "literalpath", "lp", "pspath", "filter", "include", "exclude", "depth", "attributes"];

/// The names a command hands on through the pipe.
pub fn piped_paths(name: &str, rest: &Args, shell: Shell) -> Vec<Word> {
    if name == "find" {
        return find_paths(rest);
    }
    if shell != Shell::Ps {
        return path_words(name, rest).iter().flat_map(Word::texts).collect();
    }
    if !is_in(PIPE_ITEMS, name) {
        return vec![];
    }
    let (mut paths, mut filters, mut places, mut i): (Vec<Word>, Vec<Word>, Vec<&Word>, _) = (vec![], vec![], vec![], 0);
    while let Some(word) = rest.get(i) {
        i += 1;
        if !word.is_flag() {
            places.push(word);
            continue;
        }
        let (param, value) = ps_param(word, ITEM_OPTS);
        let Some(param) = param else { continue };
        let value = value.map(Word::from).or_else(|| {
            i += 1;
            rest.get(i - 1).cloned()
        });
        if let Some(v) = value {
            if is_in(ITEM_PATH, param) {
                paths.extend(v.texts());
            } else if is_in(ITEM_FILTER, param) {
                filters.extend(v.texts());
            }
        }
    }
    paths.extend(places.first().iter().flat_map(|w| w.texts()));
    filters.extend(places.get(1).iter().flat_map(|w| w.texts()));
    if paths.is_empty() {
        paths.push(".".into());
    }
    let both: Vec<Word> = paths.iter().flat_map(|p| filters.iter().map(move |f| format!("{}/{}", p.trim_end_matches(['/', '\\']), f.s).into())).collect();
    if both.is_empty() { paths } else { both }
}

/// The names `find` gives: its starts, narrowed by -name and -path.
pub fn find_paths(rest: &[Word]) -> Vec<Word> {
    let mut i = 0;
    while let Some(w) = rest.get(i).filter(|w| is_in(&["-H", "-L", "-P", "-D"], w) || w.starts_with("-O")) {
        i += if *w == "-D" { 2 } else { 1 };
    }
    let mut starts = vec![];
    while let Some(w) = rest.get(i).filter(|w| !w.is_flag() && !is_in(&["(", "!", ")"], w)) {
        starts.extend(w.texts());
        i += 1;
    }
    if starts.is_empty() {
        starts.push(".".into());
    }
    let (mut narrowed, mut negate) = (vec![], false);
    while let Some(word) = rest.get(i) {
        let low = word.to_lowercase();
        if is_in(FIND_EXEC, word) {
            while rest.get(i).is_some_and(|w| *w != ";" && *w != "+") {
                i += 1;
            }
        } else if is_in(&["-o", "-or", ","], word) {
            return starts;
        } else if is_in(&["!", "-not"], word) {
            negate = true;
            i += 1;
            continue;
        } else if let Some(value) = rest.get(i + 1).filter(|_| is_in(FIND_NAME, &low) || is_in(FIND_PATH, &low)) {
            if !negate {
                if is_in(FIND_NAME, &low) {
                    narrowed.extend(starts.iter().map(|s| Word::from(format!("{}/{}", s.trim_end_matches(['/', '\\']), value.s))));
                } else {
                    narrowed.push(value.clone());
                }
            }
            i += 1;
        }
        negate = false;
        i += 1;
    }
    if narrowed.is_empty() { starts } else { narrowed }
}

fn find_exec(rest: &Args, shell: Shell, depth: usize, values: &Shared, out: &mut Vec<Cmd>) {
    let mut i = 0;
    while i < rest.len() {
        if !is_in(FIND_EXEC, nth(rest, i)) {
            i += 1;
            continue;
        }
        let end = from(rest, i + 1).iter().position(|w| *w == ";" || *w == "+").map_or(rest.len(), |k| i + 1 + k);
        let (args, _) = strip_wrappers(rest.get(i + 1..end).unwrap_or(&[]), shell);
        if let Some((head, inner)) = args.split_first() {
            let name = command_name(head);
            let inner = Args { piped: find_paths(rest), ..Args::from(inner) };
            let scripts = run_scripts(&name, &inner);
            let vals = run_values(&name, &inner, values);
            out.push(Cmd { name, rest: Rc::new(inner) });
            for (text, sh) in scripts {
                if depth < 8 {
                    commands_into(&text, sh, depth + 1, &vals, &mut None, out);
                }
            }
        }
        i = end + 1;
    }
}

/// The commands `find -exec` starts.
pub fn found_commands(rest: &Args) -> Vec<Cmd> {
    let mut out = vec![];
    find_exec(rest, Shell::Bash, 0, &Shared::default(), &mut out);
    out
}

/// The scripts a command runs out of its own words.
pub fn run_scripts(name: &str, rest: &Args) -> Vec<(String, Shell)> {
    let Some((text, shell)) = string_run(name, rest) else { return vec![] };
    if text.contains("{}") && !rest.piped.is_empty() {
        return rest.piped.iter().take(16).map(|p| (text.replace("{}", p), shell)).collect();
    }
    vec![(text, shell)]
}

/// What `$1`, `$@` hold in `bash -c '...' name a b`.
fn run_values(name: &str, rest: &Args, values: &Shared) -> Shared {
    let flag = rest.iter().position(|a| re!("-[a-z]*c[a-z]*").is(a)).filter(|_| is_in(SHELL_NAMES, name));
    let Some(flag) = flag else { return values.clone() };
    let extra = from(rest, flag + 2);
    let strs = |v: &[Word]| v.iter().map(|w| w.s.clone()).collect::<Vec<_>>();
    let mut params: Vec<Option<Vec<String>>> = extra
        .iter()
        .map(|w| {
            if w.contains("{}") && !rest.piped.is_empty() {
                Some(rest.piped.iter().map(|p| w.replace("{}", p)).collect())
            } else {
                (!w.unknown).then(|| strs(&w.texts()))
            }
        })
        .collect();
    if !rest.piped.is_empty() && !extra.iter().any(|w| w.contains("{}")) {
        params.push(Some(strs(&rest.piped)));
    }
    if params.is_empty() {
        return values.clone();
    }
    let mut out = values.borrow().clone();
    for (k, v) in params.iter().take(10).enumerate() {
        out.insert(k.to_string(), v.clone());
    }
    let all: Option<Vec<Vec<String>>> = params.get(1..).unwrap_or(&[]).iter().cloned().collect();
    let all = all.map(|v| v.concat());
    out.insert("@".into(), all.clone());
    out.insert("*".into(), all);
    Rc::new(RefCell::new(out))
}

/// A word with a back stroke bash takes away, as bash reads it.
fn as_read(word: &Word) -> Word {
    match word.bare.as_ref().filter(|b| !b.is_empty() && re!(READ_WORD).is(b)) {
        None => word.clone(),
        Some(b) => Word { s: b.clone(), alts: vec![b.clone(), word.s.clone()], plain: false, bare: None, ..word.clone() },
    }
}

/// The commands that run when the first word is an alias, or a name whose text the line sets.
fn name_means(args: &[Word], values: &Values, shell: Shell) -> Vec<Vec<Word>> {
    let Some((head, rest)) = args.split_first() else { return vec![] };
    let key = format!("alias {}", if shell == Shell::Ps { head.to_lowercase() } else { head.s.clone() });
    if let Some(said) = values.get(&key).filter(|_| !head.quoted) {
        let said = said.as_ref().and_then(|s| s.first()).map_or("", String::as_str);
        let mut made: Vec<Vec<Word>> = parse(said, shell).into_iter().map(|w| w.w).filter(|w| !w.is_empty()).collect();
        if let Some(end) = made.last_mut() {
            end.extend_from_slice(rest);
        }
        return if made.last().is_some_and(|w| format!("alias {}", first(w)) != key) { made } else { vec![] };
    }
    if shell != Shell::Bash || !head.contains('$') || head.unknown || head.plain {
        return vec![];
    }
    let with = |mut w: Vec<Word>| {
        w.extend_from_slice(rest);
        w
    };
    if let Some(default) = re!(DEFAULT_HEAD).full(head) {
        let put = values.get(default.g(1)).and_then(Option::as_ref).filter(|v| !v.is_empty()).and_then(|v| v.first());
        return vec![with(words_of(put.map_or(default.g(2), String::as_str)))];
    }
    if head.alts.is_empty() || head.alts.iter().any(|a| a.contains('$')) {
        return vec![];
    }
    let mut out = vec![with(head.texts())];
    out.extend(head.alts.iter().skip(1).filter(|a| !a.starts_with('-')).map(|a| with(vec![a.as_str().into()])));
    out
}

const ALIAS_OPTS: &[&str] = &["name", "value", "option", "scope", "description", "force", "passthru"];

fn note_alias(name: &str, rest: &Args, values: &mut Values, shell: Shell) {
    if shell == Shell::Ps && name.starts_with('$') && first(rest) == "=" && rest.len() > 2 {
        let held = from(rest, 2).iter().filter(|w| !w.starts_with('-')).map(|w| w.s.clone()).collect();
        values.insert(format!("held {}", name.trim_matches(['$', '{', '}'])), Some(held));
    } else if shell == Shell::Bash && is_in(&["read", "mapfile", "readarray"], name) {
        if let Some(cut) = rest.iter().position(|w| *w == "<") {
            for w in rest.iter().take(cut).filter(|w| re!(r"[A-Za-z_]\w*").is(w)) {
                values.insert(format!("held {}", w.s), Some(rest.get(cut + 1).iter().map(|f| f.s.clone()).collect()));
            }
        }
    }
    if shell == Shell::Bash && name == "alias" {
        for word in rest.iter() {
            if let Some((key, said)) = word.split_once('=').filter(|(k, v)| !k.is_empty() && !v.is_empty()) {
                values.insert(format!("alias {key}"), Some(vec![said.to_owned()]));
            }
        }
    } else if shell == Shell::Ps && is_in(ALIAS_MAKERS, name) {
        let (mut given, mut free, mut k): (BTreeMap<&str, String>, Vec<String>, _) = (BTreeMap::new(), vec![], 0);
        while let Some(w) = rest.get(k) {
            k += 1;
            if !w.starts_with('-') {
                free.push(w.s.clone());
                continue;
            }
            let (param, value) = ps_param(w, ALIAS_OPTS);
            if matches!(param, Some("force" | "passthru")) {
                continue;
            }
            let value = value.filter(|v| !v.is_empty()).unwrap_or_else(|| {
                k += 1;
                nth(rest, k - 1).to_owned()
            });
            given.insert(param.unwrap_or(""), value);
        }
        let mut free = free.into_iter();
        let mut take = |key: &str| given.get(key).filter(|v| !v.is_empty()).cloned().or_else(|| free.next()).unwrap_or_default();
        let (alias, said) = (take("name"), take("value"));
        if !alias.is_empty() && !said.is_empty() {
            values.insert(format!("alias {}", alias.to_lowercase()), Some(vec![said]));
        }
    }
}

/// The scripts a shell gets from a heredoc or a here-string.
fn shell_input(line: &str) -> Vec<String> {
    let mut out = vec![];
    for (text, bodies) in line_segments(line, Shell::Bash) {
        for words in parse(&text, Shell::Bash) {
            let (args, _) = strip_wrappers(&words.w.iter().map(as_read).collect::<Vec<_>>(), Shell::Bash);
            let Some((_, given)) = args.split_first().filter(|(h, _)| is_in(SHELL_NAMES, &command_name(h))) else { continue };
            let here = given.iter().position(|w| w.starts_with("<<")).unwrap_or(given.len());
            let flags: Vec<&Word> = given.iter().take(here).filter(|w| w.starts_with('-')).collect();
            if flags.iter().any(|w| re!("-[a-z]*c[a-z]*").is(w)) || flags.len() < here && !flags.iter().any(|w| re!("-[a-z]*s[a-z]*").is(w)) {
                continue;
            }
            out.extend(bodies.iter().map(|b| b.text.clone()));
            if let Some(told) = nth(given, here).strip_prefix("<<<") {
                out.push(if told.is_empty() { nth(given, here + 1).to_owned() } else { told.to_owned() });
            }
        }
    }
    out
}

/// Every command a line runs, in the order it meets them.
pub fn simple_commands(line: &str, shell: Shell) -> Vec<Cmd> {
    commands_with(line, shell, 0, &Shared::default())
}

pub fn commands_with(line: &str, shell: Shell, depth: usize, values: &Shared) -> Vec<Cmd> {
    let mut out = vec![];
    commands_into(line, shell, depth, values, &mut None, &mut out);
    out
}

/// As `simple_commands`, and the texts PowerShell reads.
pub fn commands_and_scripts(line: &str, shell: Shell) -> (Vec<Cmd>, Vec<String>) {
    let (mut out, mut scripts) = (vec![], Some(vec![]));
    commands_into(line, shell, 0, &Shared::default(), &mut scripts, &mut out);
    (out, scripts.unwrap_or_default())
}

#[derive(Default)]
struct Pipe {
    piped: Vec<Word>,
    fed: Vec<Cmd>,
}

fn commands_into(line: &str, shell: Shell, depth: usize, values: &Shared, scripts: &mut Option<Vec<String>>, out: &mut Vec<Cmd>) {
    if let (Shell::Ps, Some(s)) = (shell, scripts.as_mut()) {
        s.push(line.to_owned());
    }
    let mut pipes: BTreeMap<usize, Pipe> = BTreeMap::new();
    let pieces = parse_seps(line, shell, &mut values.borrow_mut());
    let mut found: Vec<(usize, String, Vec<Word>)> = pieces.into_iter().rev().map(|(b, w)| (w.depth, b, w.w)).collect();
    if shell == Shell::Bash && line.contains("<<") && depth < 8 && re!(SHELL_WORD).has(line) {
        for script in shell_input(line) {
            commands_into(&script, shell, depth + 1, values, scripts, out);
        }
    }
    let mut renamed = 0;
    while let Some((level, before, words)) = found.pop() {
        if is_in(PIPE_RESET, &before) {
            pipes.insert(level, Pipe::default());
        }
        let bash = shell == Shell::Bash;
        let lead = if bash { words.iter().take_while(|w| re!(r"[A-Za-z_]\w*=").starts(w).is_some()).map(|w| w.s.clone()).collect() } else { vec![] };
        let (args, wrappers) = if bash { strip_wrappers(&words.iter().map(as_read).collect::<Vec<_>>(), shell) } else { strip_wrappers(&words, shell) };
        let Some((head, tail)) = args.split_first() else { continue };
        let stands_for = name_means(&args, &values.borrow(), shell);
        if !stands_for.is_empty() && renamed < 200 {
            renamed += 1;
            found.extend(stands_for.into_iter().enumerate().rev().map(|(k, w)| (level, if k == 0 { before.clone() } else { ";".into() }, w)));
            continue;
        }
        let name = command_name(head);
        let pipe = pipes.entry(level).or_default();
        let mut rest = Args::from(tail);
        note_alias(&name, &rest, &mut values.borrow_mut(), shell);
        (rest.ps, rest.cmd, rest.first) = (shell == Shell::Ps, shell == Shell::Cmd, head.s.clone());
        rest.text = rest.ps && rest.is_empty() && head.quoted;
        (rest.fed, rest.lead, rest.values) = (pipe.fed.clone(), lead, Some(values.clone()));
        if rest.ps || wrappers.iter().any(|w| w == "xargs") {
            rest.piped = pipe.piped.clone();
        }
        let rest = Rc::new(rest);
        let cmd = Cmd { name: name.clone(), rest: rest.clone() };
        pipe.fed.push(cmd.clone());
        out.push(cmd);
        pipe.piped.extend(piped_paths(&name, &rest, shell));
        if rest.ps && args.iter().all(|w| w.quoted && !w.unknown) {
            pipe.piped.extend(args.iter().flat_map(Word::texts).filter(|a| !a.is_empty()));
        }
        if name == "find" {
            find_exec(&rest, shell, depth, values, out);
        }
        for (text, sh) in run_scripts(&name, &rest) {
            if depth < 8 {
                commands_into(&text, sh, depth + 1, &run_values(&name, &rest, values), scripts, out);
            }
        }
    }
}

/// The words that are no option, in small letters.
pub fn positional(name: &str, rest: &[Word]) -> Vec<String> {
    let (mut out, mut i, with_value) = (vec![], 0, opts_with_value(name));
    while let Some(w) = rest.get(i) {
        if w.is_flag() {
            i += usize::from(is_in(with_value, w));
        } else {
            out.push(w.to_lowercase());
        }
        i += 1;
    }
    out
}

pub fn fd_dup() -> &'static rules::Re {
    re!(FD_DUP)
}

/// The line without `2>&1`: what most checks read.
pub fn no_dups(line: &str) -> String {
    fd_dup().sub(line, |_| " ".into())
}

pub fn redirect_word(word: &str) -> bool {
    word.contains('>') && !fd_dup().is(word)
}

pub fn filter_files(name: &str, rest: &[Word], with_value: &[&str]) -> bool {
    if is_in(&["grep", "egrep", "fgrep"], name) {
        return !path_words(name, &rest.into()).is_empty();
    }
    let mut i = 0;
    while let Some(w) = rest.get(i).filter(|w| w.is_flag()) {
        i += if is_in(with_value, w) { 2 } else { 1 };
    }
    i < rest.len()
}

pub fn quote_blank(word: &str) -> String {
    if !re!(r"\s").has(word) || word.contains('"') && word.contains('\'') {
        word.to_owned()
    } else if word.contains('"') {
        format!("'{word}'")
    } else {
        format!("\"{word}\"")
    }
}

// ---------------------------------------------------------------- a program that gets its script as text

/// `Start-Process`: the line it starts.
fn started(args: &Args) -> Option<(String, Shell)> {
    let (mut file, mut list, mut loose, mut i): (Option<Vec<String>>, Option<Vec<String>>, Vec<Vec<String>>, _) = (None, None, vec![], 0);
    let value_at = |mut k: usize| {
        let (mut parts, mut more) = (vec![], true);
        while let Some(w) = args.get(k).filter(|_| more) {
            more = w.ends_with(',') || args.get(k + 1).is_some_and(|n| n.starts_with(','));
            parts.extend(w.texts().iter().map(|t| t.trim_matches(',').to_owned()).filter(|t| !t.is_empty()));
            k += 1;
        }
        (parts, k.saturating_sub(1))
    };
    while let Some(w) = args.get(i) {
        let option = (!w.quoted).then(|| re!(r"-([A-Za-z]+)(?::(.*))?", S).full(w)).flatten();
        if let Some(m) = option {
            let key = m.g(1).to_lowercase();
            if key.len() > 1 && ["wait", "passthru", "nonewwindow", "usenewenvironment", "loaduserprofile"].iter().any(|o| o.starts_with(&key)) {
                i += 1;
                continue;
            }
            let (value, end) = m.get(2).map_or_else(|| value_at(i + 1), |v| (vec![v.to_owned()], i));
            i = end.max(i);
            if "filepath".starts_with(&key) || key == "literalpath" {
                file.get_or_insert(value);
            } else if "argumentlist".starts_with(&key) || key == "args" {
                list.get_or_insert(value);
            }
        } else {
            let (value, end) = value_at(i);
            i = end;
            loose.push(value);
        }
        i += 1;
    }
    let mut loose = loose.into_iter();
    let file = file.or_else(|| loose.next()).unwrap_or_default().join(" ");
    let text = list.or_else(|| loose.next()).unwrap_or_default().join(" ");
    if file.is_empty() {
        return None;
    }
    let program = command_name(&file);
    if is_in(&["powershell", "pwsh"], &program) {
        return match powershell_run(&words_of(&text))?.1 {
            None => Some((format!("powershell {text}"), Shell::Cmd)),
            Some(t) => Some((t, Shell::Ps)),
        };
    }
    if program == "cmd" || is_in(SHELL_NAMES, &program) {
        let words = if program == "cmd" { words_of(&text) } else { parse(&text, Shell::Cmd).into_iter().flat_map(|w| w.w).collect() };
        return string_run(&program, &words.into());
    }
    Some((py::strip(&format!("{} {text}", quote_blank(&file))).to_owned(), Shell::Cmd))
}

pub fn string_run(name: &str, args: &Args) -> Option<(String, Shell)> {
    match name {
        "bash" | "sh" | "zsh" | "dash" | "ksh" => {
            let flag = args.iter().position(|a| re!("-[a-z]*c[a-z]*").is(a))?;
            args.get(flag + 1).map(|w| (w.s.clone(), Shell::Bash))
        }
        "cmd" => {
            let flag = args.iter().position(|a| is_in(&["/c", "/k", "/r", "//c", "//k", "//r"], &a.to_lowercase()))?;
            Some((join(from(args, flag + 1)), Shell::Cmd))
        }
        "powershell" | "pwsh" => powershell_run(args)?.1.map(|t| (t, Shell::Ps)),
        "eval" => Some((join(args), Shell::Bash)),
        "start-process" | "saps" => started(args),
        "start" if args.ps => started(args),
        "invoke-expression" | "iex" => {
            let words: Vec<&str> = args.iter().filter(|a| !(a.is_flag() && "-command".starts_with(&a.to_lowercase()))).map(|w| w.s.as_str()).collect();
            Some((words.join(" "), Shell::Ps))
        }
        _ => None,
    }
}

#[derive(PartialEq, Clone, Copy)]
pub enum PsKind {
    Command,
    Encoded,
    File,
    Value,
    Flag,
}

fn ps_option(word: &str) -> Option<(PsKind, Option<String>)> {
    let m = re!(r"(?:--?|/)([A-Za-z]+)(?::(.*))?", S).full(word)?;
    let (key, value) = (m.g(1).to_lowercase(), m.get(2).map(str::to_owned));
    let kind = if is_in(&["e", "ec"], &key) || key.len() > 1 && "encodedcommand".starts_with(&key) {
        PsKind::Encoded
    } else if "command".starts_with(&key) {
        PsKind::Command
    } else if is_in(&["f", "fi"], &key) || key.len() > 2 && "file".starts_with(&key) {
        PsKind::File
    } else if is_in(PS_VALUE_SHORT, &key) || key.len() > 2 && PS_VALUE_OPTS.iter().any(|o| o.starts_with(&key)) {
        PsKind::Value
    } else {
        PsKind::Flag
    };
    Some((kind, value))
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let body = re!("([A-Za-z0-9+/]*)={0,2}").full(text)?;
    let (mut out, mut held, mut n) = (vec![], 0u32, 0);
    for b in body.g(1).bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        held = held << 6 | u32::from(v);
        n += 1;
        if n % 4 == 0 {
            out.extend_from_slice(held.to_be_bytes().get(1..).unwrap_or(&[]));
            held = 0;
        }
    }
    let pads = text.len() - body.g(1).len();
    match (n % 4, pads) {
        (0, _) => {}
        (2, 2) => out.push((held >> 4) as u8),
        (3, 1..) => out.extend([(held >> 10) as u8, (held >> 2) as u8]),
        _ => return None,
    }
    Some(out)
}

/// The text of `-EncodedCommand`; None: it is none.
fn decode_encoded(value: &str) -> Option<String> {
    let raw = base64(py::strip(value).trim_matches(['\'', '"'])).filter(|r| !r.is_empty() && r.len() % 2 == 0)?;
    let units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c.first().copied().unwrap_or(0), c.last().copied().unwrap_or(0)])).collect();
    let text = String::from_utf16(&units).ok()?.trim_start_matches('\u{feff}').to_owned();
    (!text.is_empty() && text.chars().all(|c| py::is_printable(c) || matches!(c, '\t' | '\r' | '\n'))).then_some(text)
}

/// What a PowerShell is told to run: the way, and the text (None: it cannot be read).
pub fn powershell_run(args: &[Word]) -> Option<(PsKind, Option<String>)> {
    let mut k = 0;
    while let Some(w) = args.get(k) {
        let (kind, value) = ps_option(w)?;
        match kind {
            PsKind::Command => {
                let said: Vec<&str> = value.as_deref().filter(|v| !v.is_empty()).into_iter().chain(from(args, k + 1).iter().map(|w| w.s.as_str())).collect();
                return Some((kind, Some(said.join(" "))));
            }
            PsKind::Encoded => {
                let texts = match (value, args.get(k + 1)) {
                    (Some(v), _) => vec![v.into()],
                    (None, Some(w)) => if w.unknown { vec![] } else { w.texts() },
                    (None, None) => return Some((kind, Some(String::new()))),
                };
                let decoded: Option<Vec<String>> = texts.iter().map(|t| decode_encoded(t)).collect();
                return Some((kind, decoded.filter(|d| !d.is_empty()).map(|d| d.join("\n"))));
            }
            PsKind::File => return None,
            _ => k += if kind == PsKind::Value && value.is_none() { 2 } else { 1 },
        }
    }
    None
}

/// The commands of a line that stand in `-EncodedCommand`, as text.
pub fn encoded_commands(line: &str, shell: Shell) -> Vec<String> {
    simple_commands(line, shell)
        .iter()
        .filter(|c| is_in(&["powershell", "pwsh"], &c.name))
        .filter_map(|c| powershell_run(&c.rest).filter(|f| f.0 == PsKind::Encoded).and_then(|f| f.1))
        .collect()
}

// ---------------------------------------------------------------- names and pieces of the line itself

/// The pieces of a line between its own separators, each with the one before it.
pub fn top_segments(line: &str, shell: Shell) -> Vec<(&'static str, &str)> {
    let bash = shell == Shell::Bash;
    let seps: &[&'static str] = if bash { &["&&", "||", ";", "|", "&", "\n", "(", ")", "{", "}"] } else { &["&&", "||", ";", "|", "\n"] };
    let esc = if bash { '\\' } else { '`' };
    let (mut out, mut start, mut before, mut quote, mut i) = (vec![], 0, "", None, 0);
    while let Some(c) = at(line, i) {
        let wide = c.len_utf8();
        let next = || at(line, i + wide).map_or(1, char::len_utf8);
        if quote.is_some() {
            i += wide + if c == esc && quote == Some('"') { next() } else { 0 };
            if Some(c) == quote {
                quote = None;
            }
        } else if c == esc {
            i += wide + next();
        } else if shell == Shell::Ps && matches!(c, '@' | '#' | '<') {
            i = ps_here_end(line, i).map(|h| h.1).or_else(|| ps_comment_end(line, i).filter(|e| *e > 0)).unwrap_or(i + 1);
        } else if matches!(c, '\'' | '"') {
            quote = Some(c);
            i += 1;
        } else if c == '`' && bash || on(line, i, "$(") || shell == Shell::Ps && c == '(' {
            i = matching_end(line, i + usize::from(c == '$'));
        } else if on(line, i, "${") {
            i = find(line, "}", i).map_or(line.len(), |e| e + 1);
        } else if let Some(sep) = seps.iter().find(|s| on(line, i, s)) {
            out.push((before, cut(line, start, i)));
            i += sep.len();
            (before, start) = (sep, i);
        } else {
            i += wide;
        }
    }
    out.push((before, cut(line, start, line.len())));
    out
}

/// A command whose name is known only when it runs: the words that say so.
pub fn dynamic_exec(line: &str, shell: Shell) -> Option<String> {
    let bash = match shell {
        Shell::Bash => true,
        Shell::Ps => false,
        Shell::Cmd => return None,
    };
    let line = if bash { strip_heredocs(line) } else { line.to_owned() };
    let line = line.as_str();
    let (esc, seps) = if bash { ('\\', ";&|\n(){}") } else { ('`', ";|\n(){}") };
    let (mut start, mut call): (bool, Option<String>) = (true, None);
    let word = |raw: &str, start: &mut bool, call: &mut Option<String>| -> Option<String> {
        if !*start {
            return None;
        }
        if bash {
            if re!(DYNAMIC_HEAD).starts(raw).is_some() {
                return Some(raw.to_owned());
            }
            *start = re!(r"\w+=.*", S).is(raw) || is_in(WRAPPERS, raw) || is_in(SHELL_KEYWORDS, raw);
            return None;
        }
        if let Some(how) = call.take() {
            *start = false;
            if is_in(&["&", "."], &how) && re!(PS_VAR, I).is(raw) {
                return None;
            }
            return (raw.starts_with(['$', '(']) || raw.starts_with('"') && raw.contains('$')).then(|| raw.to_owned());
        }
        if is_in(CALL_WORDS, &raw.to_lowercase()) { *call = Some(raw.to_owned()) } else { *start = false }
        None
    };
    let (mut quote, mut begin, mut i): (Option<char>, Option<usize>, usize) = (None, None, 0);
    while let Some(c) = at(line, i) {
        let wide = c.len_utf8();
        if quote == Some('\'') {
            if c == '\'' {
                quote = None;
            }
            i += wide;
        } else if c == esc && i + wide < line.len() {
            begin.get_or_insert(i);
            i += wide + at(line, i + wide).map_or(1, char::len_utf8);
        } else if bash && (c == '`' || on(line, i, "$(") && !on(line, i, "$((")) {
            begin.get_or_insert(i);
            let end = matching_end(line, i + usize::from(c == '$'));
            if let Some(inner) = dynamic_exec(cut(line, i + 2 - usize::from(c == '`'), end - 1), shell) {
                return Some(inner);
            }
            i = end;
        } else if on(line, i, "${") {
            begin.get_or_insert(i);
            i = find(line, "}", i).map_or(line.len(), |e| e + 1);
        } else if quote.is_some() {
            if c == '"' {
                quote = None;
            }
            i += wide;
        } else {
            if matches!(c, '\'' | '"') {
                begin.get_or_insert(i);
                quote = Some(c);
            } else if matches!(c, ' ' | '\t' | '\r') || seps.contains(c) {
                if let Some(b) = begin.take() {
                    if let Some(hit) = word(cut(line, b, i), &mut start, &mut call).filter(|h| !h.is_empty()) {
                        return Some(hit);
                    }
                }
                if seps.contains(c) {
                    if let Some(how) = &call {
                        let c = c.to_string();
                        return Some(format!("{how} {}", if c == "\n" { "(end)" } else { &c }));
                    }
                    start = true;
                }
            } else {
                begin.get_or_insert(i);
            }
            i += wide;
        }
    }
    let hit = begin.and_then(|b| word(cut(line, b, line.len()), &mut start, &mut call)).filter(|h| !h.is_empty());
    hit.or_else(|| call.map(|c| format!("{c} (nothing after it)")))
}

fn known_interpreter(name: &str) -> Option<String> {
    if re!(r"(?i)py(?:thon)?\d*(?:_?(?:exe|bin|cmd|path))?").is(name) {
        return Some("python".into());
    }
    re!(r"(?i)(node|npm|npx|git|bash|sh|pwsh|powershell|uv|java|ruby|perl|make|cmake|cargo|go|dotnet|blender|unity)(?:_?(?:exe|bin|cmd|path))?").full(name).map(|m| m.g(1).to_lowercase())
}

pub type Names = BTreeMap<String, Option<String>>;

/// The text of `NAME='...'`; None: known only when it runs.
pub fn bash_value(raw: &str, values: &Names) -> Option<String> {
    let inner = match raw.chars().next() {
        Some('\'') => return Some(cut(raw, 1, raw.len() - 1).to_owned()),
        Some('"') => cut(raw, 1, raw.len() - 1),
        _ => return Some(raw.to_owned()),
    };
    let mut unknown = false;
    let text = re!(BASH_INNER_VAR).sub(inner, |m| {
        let value = values.get(m.first_group().unwrap_or("")).cloned().flatten();
        unknown |= value.is_none();
        value.unwrap_or_default()
    });
    (!unknown && !text.contains('$')).then_some(text)
}

pub fn shell_quote(w: &str) -> String {
    format!("'{}'", w.replace('\'', "'\\''"))
}

fn bash_words(value: &str, quoted: bool) -> String {
    let words = if quoted { vec![value] } else { py::split(value) };
    let out: Vec<String> = words.into_iter().map(|w| if re!(SAFE_WORD).is(w) { w.to_owned() } else { shell_quote(w) }).collect();
    Some(out.join(" ")).filter(|t| !t.is_empty()).unwrap_or_else(|| "''".into())
}

/// The line with `$NAME` as a command written out, and a name nothing on the line sets.
pub fn resolve_names(line: &str, shell: Shell) -> (String, Option<String>) {
    if shell == Shell::Cmd {
        return (line.to_owned(), None);
    }
    let bash = shell == Shell::Bash;
    let fold = |n: &str| if bash { n.to_owned() } else { n.to_lowercase() };
    let (mut values, mut out, mut missing): (Names, String, Option<String>) = (Names::new(), String::new(), None);
    let line = if bash { no_dups(line) } else { line.to_owned() };
    for (before, text) in top_segments(&line, shell) {
        let head = if bash { re!(BASH_VAR_HEAD, S) } else { re!(PS_VAR_HEAD, I | S) }.starts(text);
        let assign = if bash { re!(BASH_ASSIGN, S) } else { re!(PS_ASSIGN, I | S) }.full(text);
        let any = if bash { re!(r"\s*(?:(?:export|readonly|local|declare)\s+(?:-\w+\s+)*)?([A-Za-z_]\w*)=") } else { re!(r"\s*\$(?:env:)?([A-Za-z_]\w*)\s*=(?!=)", I) }.starts(text);
        let (line, mut text) = (text, text.to_owned());
        if let Some(h) = head {
            let name = h.g(3);
            match values.get(&fold(name)).cloned().unwrap_or_else(|| known_interpreter(name)) {
                None => {
                    missing.get_or_insert_with(|| name.to_owned());
                }
                Some(v) => {
                    let (a, b) = h.span(2).unwrap_or((0, 0));
                    let v = if bash { bash_words(&v, h.g(2).starts_with('"')) } else { v };
                    text = format!("{}{v}{}", cut(line, 0, a), cut(line, b, line.len()));
                }
            }
        } else if let Some(m) = assign {
            let value = if bash { bash_value(m.g(2), &values) } else { Some(m.g(2).to_owned()) };
            values.insert(fold(m.g(1)), value);
        } else if let Some(m) = any {
            values.insert(fold(m.g(1)), None);
        } else if let Some(m) = bash.then(|| re!(NAMES_HEAD, S).starts(line)).flatten() {
            if missing.is_none() {
                missing = re!(BASH_INNER_VAR).all(m.g(1)).iter().filter_map(rules::Match::first_group).find(|n| values.get(*n).cloned().flatten().is_none()).map(str::to_owned);
            }
        }
        out += before;
        out += &text;
    }
    (out, missing)
}

// ---------------------------------------------------------------- a program nobody can read before it runs

fn fetches_name() -> &'static rules::Re {
    re!(FETCHES, I)
}

const SHELLS_READ: &[&str] = &["bash", "sh", "zsh", "dash", "ksh", "ash", "fish", "csh", "tcsh"];

/// For a program that reads its code from the input: the options that give code another way, and the options with a value.
fn reads_code(name: &str) -> Option<(&'static rules::Re, &'static [&'static str])> {
    Some(match name {
        n if is_in(SHELLS_READ, n) => (re!(r"-[a-z]*c[a-z]*|--version|--help"), &["-o", "-O", "--rcfile", "--init-file"]),
        "python" | "py" | "pypy" => (re!(r"-[a-zA-Z]*[cmVh].*|--version|--help.*"), &["-W", "-X"]),
        "node" => (re!(r"-e|-p|-pe|--eval(?:=.*)?|--print(?:=.*)?|-v|-h|--version|--help|--v8-options|--check|-c"), &["-r", "--require", "--import"]),
        "perl" => (re!(r"-(?:[a-zA-Z]*[eEnpv].*|c)|--version|--help"), &["-I"]),
        "ruby" => (re!(r"-[a-zA-Z]*[envp].*|--version|--help"), &["-I", "-r"]),
        "php" => (re!(r"-[rfRFBlvhi].*|--version|--help"), &["-d", "-c"]),
        _ => return None,
    })
}

pub fn is_code_reader(name: &str) -> bool {
    reads_code(name).is_some()
}

/// The first command of a text, without what runs in its `$( )`.
fn own_command(text: &str, shell: Shell) -> Option<(String, Vec<Word>)> {
    let words = parse(text, shell).into_iter().find(|w| w.depth == 0)?;
    let (args, _) = strip_wrappers(&words.w, shell);
    let (head, rest) = args.split_first()?;
    Some((command_name(head), rest.to_vec()))
}

/// Does this text print what it fetches?
fn fetches(text: &str) -> bool {
    let Some((name, rest)) = own_command(text, Shell::Bash).filter(|(n, _)| fetches_name().is(n)) else { return false };
    let shown = |t: &str| re!(r"-|/dev/(?:stdout|fd/1)|/proc/self/fd/1|.*\$.*").is(t);
    let mut saved = name == "wget";
    for (k, word) in rest.iter().enumerate() {
        let then = nth(&rest, k + 1);
        if re!(r"\d?>>?").is(word) && !word.starts_with('2') || re!(r"1?>>?[^&].*").is(word) {
            return shown(if word.ends_with('>') { then } else { word.trim_start_matches(['1', '>']) });
        }
        let long = re!(r"--output(?:-document)?(?:=(.*))?").full(word);
        let short = if name == "wget" { re!(r"-(?!-)[a-zA-Z]*O(.*)") } else { re!(r"-(?!-)[a-zA-Z#]*o(.*)") }.full(word);
        if let Some(m) = long.or(short) {
            saved = !shown(Some(m.g(1)).filter(|t| !t.is_empty()).unwrap_or(then));
        } else if name == "curl" && re!(r"-(?!-)[a-zA-Z#]*O|--remote-name(?:-all)?").is(word) {
            saved = true;
        }
    }
    !saved
}

fn reader(name: &str, rest: &[Word]) -> Option<(String, Vec<Word>)> {
    let (name, rest) = if name == "busybox" && !rest.is_empty() { (first(rest), from(rest, 1)) } else { (name, rest) };
    let name = re!(r"^(python|pypy)[\d.]+$").sub(name, |m| m.g(1).to_owned());
    reads_code(&name).map(|_| (name, no_redirects(rest)))
}

pub fn no_redirects(rest: &[Word]) -> Vec<Word> {
    let (mut out, mut skip) = (vec![], false);
    for word in rest {
        if std::mem::take(&mut skip) {
            continue;
        }
        let sent = (!word.quoted && !word.starts_with("<<<")).then(|| re!(r"[\d&*]*(?:<<<|<>|<|&?>>?[&|]?)(.*)", S).full(word)).flatten();
        match sent {
            Some(m) => skip = m.g(1).is_empty(),
            None => out.push(word.clone()),
        }
    }
    out
}

fn runs_input(name: &str, rest: &[Word]) -> bool {
    let Some((name, words)) = reader(name, rest) else { return false };
    let Some((code, valued)) = reads_code(&name) else { return false };
    if rest.iter().any(|w| re!(r"\d*<(?![<&(])").starts(w).is_some()) {
        return false;
    }
    let mut i = 0;
    while let Some(word) = words.get(i) {
        if is_in(&["-", "/dev/stdin", "/dev/fd/0"], word) || word.starts_with("-s") && is_in(SHELLS_READ, &name) {
            return true;
        }
        if code.is(word) || !word.starts_with('-') {
            return false;
        }
        i += if is_in(valued, word) { 2 } else { 1 };
    }
    true
}

/// A download that runs at once: how.
fn runs_fetched(line: &str, depth: usize) -> Option<String> {
    if !fetches_name().has(line) {
        return None;
    }
    let (pieces, mut piped, mut fetched, mut blank) = (top_segments(line, Shell::Bash), false, false, false);
    for (k, (before, text)) in pieces.iter().enumerate() {
        if *before == "|" {
            piped = fetched;
        } else if !(blank && is_in(&["(", "{", "&"], before)) {
            piped = false;
        }
        blank = py::strip(text).is_empty();
        let Some((name, rest)) = own_command(text, Shell::Bash) else { continue };
        if piped && runs_input(&name, &rest) {
            return Some(format!("| {name}"));
        }
        let (runs, read) = reader(&name, &rest).map_or((None, vec![]), |(n, r)| (Some(n), r));
        let how = runs.as_deref().and_then(reads_code);
        let opens = re!(r"<\s*$").has(text) && !re!(r"[1-9]<\s*<\s*$").has(text) && (how.is_some() || is_in(&["source", "."], &name));
        if opens && pieces.get(k + 1).is_some_and(|(b, t)| *b == "(" && fetches(t)) {
            let names: Vec<&Word> = read.iter().filter(|w| re!(r"\d?<").starts(w).is_none()).collect();
            let script = how.is_some_and(|(_, valued)| names.iter().enumerate().any(|(n, w)| !w.starts_with('-') && !(n > 0 && names.get(n - 1).is_some_and(|b| is_in(valued, b)))));
            let fed = re!(r"<\s*<\s*$").has(text);
            if !script && (fed || !names.iter().any(|w| re!("-[a-z]*s").is(w))) && !how.is_some_and(|(code, _)| names.iter().any(|w| code.is(w))) {
                return Some(format!("{name} <(curl ...)"));
            }
        }
        if let Some(m) = how.and_then(|_| re!(FETCHED_CODE).search(text)) {
            let own: Vec<Word> = parse(cut(text, 0, m.start()), Shell::Bash).iter().flat_map(|w| strip_wrappers(&w.w, Shell::Bash).0).skip(1).collect();
            if fetches(m.g(1)) && own.iter().all(|w| w.starts_with('-')) {
                return Some(format!("{name} \"$(curl ...)\""));
            }
        }
        if let Some((inner, Shell::Bash)) = string_run(&name, &rest.as_slice().into()).filter(|_| depth < 8) {
            if let Some(found) = runs_fetched(&inner, depth + 1) {
                return Some(found);
            }
        }
        fetched = piped || fetches_name().is(&name);
    }
    None
}

/// A script nobody sees: text piped into a shell, `eval` of a name, an encoded command that does not decode.
fn hidden_script(line: &str, shell: Shell, depth: usize) -> Option<String> {
    for (before, text) in top_segments(line, shell) {
        let Some((name, rest)) = own_command(text, shell) else { continue };
        let flags: Vec<Word> = rest.iter().filter(|w| !w.unknown).flat_map(Word::texts).collect();
        if before == "|" && is_in(SHELL_NAMES, &name) && flags.iter().all(|a| a.starts_with('-') && !re!("-[a-z]*c[a-z]*").is(a)) {
            return Some(format!("| {name}"));
        }
        let power = is_in(&["powershell", "pwsh"], &name);
        if before == "|" && power && has(&rest, "-") {
            return Some(format!("| {name} -"));
        }
        if name == "eval" && shell == Shell::Bash && rest.iter().any(|a| a.contains(['$', '`'])) {
            return Some("eval of an expansion".into());
        }
        if power && powershell_run(&rest).is_some_and(|f| f == (PsKind::Encoded, None)) {
            return Some(format!("{name} -EncodedCommand"));
        }
        if let Some((inner, sh)) = string_run(&name, &rest.as_slice().into()).filter(|_| depth < 8) {
            if let Some(found) = hidden_script(&inner, sh, depth + 1) {
                return Some(found);
            }
        }
    }
    None
}

/// What the program itself stops, whatever the rules file says: its name.
pub fn reason(line: &str, shell: Shell) -> Option<&'static str> {
    let (line, _) = resolve_names(line, shell);
    if let Some(hidden) = hidden_script(&line, shell, 0).or_else(|| (shell == Shell::Bash).then(|| runs_fetched(&line, 0)).flatten()) {
        return Some(if hidden.ends_with("-EncodedCommand") { "hidden.encoded" } else { "hidden.script" });
    }
    if dynamic_exec(&line, shell).is_some() {
        return Some("hidden.name");
    }
    commands_with(&line, shell, 8, &Shared::default()).iter().find_map(|c| match string_run(&c.name, &c.rest) {
        Some((inner, sh)) => reason(&inner, sh),
        None if c.name == "git" => git_reason(&c.rest),
        None => kills_by_name(&c.name, &c.rest).then_some("process.by_name"),
    })
}

fn kills_by_name(name: &str, args: &[Word]) -> bool {
    let low: Vec<String> = args.iter().map(|a| a.to_lowercase()).collect();
    match name {
        "pkill" | "killall" => true,
        "taskkill" => low.iter().any(|a| is_in(&["/im", "-im", "/fi", "-fi"], a)),
        "stop-process" | "spps" => !low.iter().any(|a| a == "-id" || a.starts_with("-id:") || re!(r"[\d,]+").is(a)),
        "kill" => low.iter().any(|a| a.chars().count() > 2 && ("-name".starts_with(a.as_str()) || "-processname".starts_with(a.as_str()))),
        _ => false,
    }
}

// ---------------------------------------------------------------- git

/// `git clean` that only lists.
pub fn only_lists(args: &[Word]) -> bool {
    let (mut dry, mut i) = (false, 0);
    while let Some(word) = args.get(i).filter(|w| **w != "--") {
        if word.starts_with("--") {
            if word.len() > 2 && "--dry-run".starts_with(&word.s) {
                dry = true;
            } else if no_dry(word) {
                dry = false;
            } else if word.len() > 2 && "--exclude".starts_with(&word.s) {
                i += 1;
            }
        } else if let Some(letters) = word.strip_prefix('-') {
            let (before, value) = letters.split_once('e').map_or((letters, None), |(a, b)| (a, Some(b)));
            dry |= before.contains('n');
            i += usize::from(value == Some(""));
        }
        i += 1;
    }
    dry
}

pub fn no_dry(word: &str) -> bool {
    word.len() > 5 && "--no-dry-run".starts_with(word)
}

pub fn subtree_push(sub: &str, args: &[Word]) -> bool {
    let words: Vec<&Word> = args.iter().filter(|a| !a.starts_with('-')).collect();
    sub == "subtree" && (words.first().is_some_and(|w| **w == "push") || words.iter().any(|w| **w == "push") && has_any(args, &["-P", "--prefix"]))
}

/// The subcommand of git and its words; `update-ref` of a branch or a tag as the command it stands for.
pub fn git_split(rest: &[Word]) -> (String, Vec<Word>) {
    let mut i = 0;
    while let Some(w) = rest.get(i).filter(|w| w.starts_with('-')) {
        i += if is_in(GIT_OPTS_WITH_VALUE, w) { 2 } else { 1 };
    }
    rest.get(i).map_or((String::new(), vec![]), |w| by_ref(&w.to_lowercase(), from(rest, i + 1)))
}

pub fn by_ref(sub: &str, args: &[Word]) -> (String, Vec<Word>) {
    let same = || (sub.to_owned(), args.to_vec());
    if sub != "update-ref" {
        return same();
    }
    let at = args.iter().position(|a| a.starts_with("refs/"));
    let found = at.and_then(|k| re!("refs/(heads|tags)/(.+)").starts(nth(args, k)));
    let gone = has(args, "-d") || re!("0{40,64}").is(nth(args, at.map_or(0, |k| k + 1)));
    if !has(args, "--stdin") && !(found.is_some() && gone) {
        return same();
    }
    match found {
        Some(m) if m.g(1) == "tags" => ("tag".into(), vec!["-d".into(), m.g(2).into()]),
        m => ("branch".into(), std::iter::once("-D").chain(m.as_ref().map(|m| m.g(2))).map(Word::from).collect()),
    }
}

pub fn git_reason(args: &[Word]) -> Option<&'static str> {
    let (sub, rest) = git_split(args);
    let head = first(&rest);
    match sub.as_str() {
        "push" => Some("git.push"),
        _ if subtree_push(&sub, &rest) => Some("git.push"),
        "reset" if has(&rest, "--hard") => Some("git.reset_hard"),
        "clean" if !only_lists(&rest) => Some("git.clean"),
        "stash" if is_in(&["", "pop", "drop", "clear", "save"], head) || head.starts_with('-') => Some("git.stash_unnamed"),
        "stash" if head == "push" && !rest.iter().any(|a| is_in(&["-m", "--message"], a) || a.starts_with("--message=")) => Some("git.stash_unnamed"),
        "worktree" if is_in(&["remove", "prune"], head) => Some("git.worktree_remove"),
        "branch" if has_any(&rest, BRANCH_DELETE) => Some("git.branch_delete"),
        "filter-branch" | "filter-repo" if !has_any(&rest, &["--analyze", "--dry-run", "--help", "-h"]) => Some("git.rewrite"),
        _ => None,
    }
}

// ---------------------------------------------------------------- the files a command reads

/// A word with an option of PowerShell that carries the value of a common parameter is not a name.
pub fn without_common(rest: &Args) -> Vec<Word> {
    let (mut out, mut i) = (vec![], 0);
    while let Some(word) = rest.get(i) {
        i += 1;
        let key = if word.starts_with('-') && !word.quoted { cut(word, 1, word.len()).to_lowercase() } else { String::new() };
        let common = is_in(PS_COMMON, &key) || rest.ps && !key.is_empty() && (is_in(PS_COMMON_SHORT, &key) || PS_COMMON.iter().filter(|p| p.starts_with(&key)).count() == 1);
        if common { i += 1 } else { out.push(word.clone()) }
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
pub enum Opt {
    Value,
    File,
    PatternFile,
    Pattern,
}

const GREP_VALUES: &[&str] = &["--max-count", "--context", "--after-context", "--before-context", "--include", "--exclude", "--exclude-dir", "--label", "--binary-files", "--devices", "--directories", "--group-separator"];
const RG_VALUES: &[&str] = &["--glob", "--iglob", "--type", "--type-not", "--threads", "--max-columns", "--encoding", "--replace", "--max-depth", "--max-filesize", "--sort", "--sortr", "--type-add", "--type-clear", "--pre", "--pre-glob", "--color", "--colors", "--context-separator", "--field-match-separator", "--path-separator"];

/// The values of a search program's options, by its short letters and its long names.
struct Search {
    letters: &'static str,
    pattern: &'static str,
    files: &'static [&'static str],
    values: &'static [&'static [&'static str]],
}

fn search_opts(name: &str) -> Option<Search> {
    Some(match name {
        "grep" | "egrep" | "fgrep" => Search { letters: "ABCmdD", pattern: "--regexp", files: &["--exclude-from"], values: &[GREP_VALUES] },
        "rg" => Search { letters: "ABCmgtTjMdEr", pattern: "--regexp", files: &["--ignore-file", "--exclude-from"], values: &[GREP_VALUES, RG_VALUES] },
        "sed" | "gsed" => Search { letters: "l", pattern: "--expression", files: &[], values: &[&["--line-length"]] },
        "awk" | "gawk" => Search { letters: "Fvil", pattern: "--source", files: &[], values: &[&["--field-separator", "--assign", "--include", "--load"]] },
        _ => return None,
    })
}

/// What an option of a search program takes: `name` is `-x` or `--long`.
pub fn search_opt(program: &str, name: &str) -> Option<Opt> {
    search_opts(program)?.kind(name)
}

impl Search {
    fn kind(&self, name: &str) -> Option<Opt> {
        if let Some(c) = name.strip_prefix('-').filter(|n| !n.starts_with('-')).and_then(|n| n.chars().next()) {
            return match c {
                'e' => Some(Opt::Pattern),
                'f' => Some(Opt::PatternFile),
                c => self.letters.contains(c).then_some(Opt::Value),
            };
        }
        if name == self.pattern {
            Some(Opt::Pattern)
        } else if name == "--file" {
            Some(Opt::PatternFile)
        } else if is_in(self.files, name) {
            Some(Opt::File)
        } else {
            self.values.iter().any(|v| is_in(v, name)).then_some(Opt::Value)
        }
    }
}

fn search_posix(spec: &Search, rest: &[Word]) -> (Vec<Word>, bool) {
    let (mut out, mut given, mut i, mut ended) = (vec![], false, 0, false);
    while let Some(word) = rest.get(i) {
        i += 1;
        if ended || !word.starts_with('-') || *word == "-" {
            out.push(word.clone());
            continue;
        }
        if *word == "--" {
            ended = true;
            continue;
        }
        let (mut kind, mut value): (_, Option<Word>) = (None, None);
        if word.starts_with("--") {
            let (opt, v) = word.split_once('=').map_or((word.s.as_str(), None), |(o, v)| (o, Some(v)));
            kind = spec.kind(opt);
            value = v.map(Word::from);
        } else {
            for (k, c) in word.char_indices().skip(1) {
                kind = spec.kind(&format!("-{c}"));
                if kind.is_some() {
                    value = Some(cut(word, k + c.len_utf8(), word.len())).filter(|v| !v.is_empty()).map(Word::from);
                    break;
                }
            }
        }
        if kind.is_some() && value.is_none() {
            value = rest.get(i).cloned();
            i += 1;
        }
        given |= matches!(kind, Some(Opt::Pattern | Opt::PatternFile));
        if let (Some(Opt::PatternFile | Opt::File), Some(v)) = (kind, value.filter(|v| !v.is_empty())) {
            out.push(v);
        }
    }
    (out, given)
}

const SLS_FILE: &[&str] = &["path", "literalpath", "pspath", "lp"];
const SLS_VALUE: &[&str] = &["include", "exclude", "encoding", "context", "culture", "inputobject"];
const SLS_NAMES: &[&str] = &["include", "exclude", "encoding", "context", "culture", "inputobject", "path", "literalpath", "pspath", "lp", "pattern", "simplematch", "casesensitive", "quiet", "list", "noemphasis", "notmatch", "allmatches", "raw"];

fn search_ps(rest: &[Word]) -> (Vec<Word>, bool) {
    let (mut out, mut given, mut i) = (vec![], false, 0);
    while let Some(word) = rest.get(i) {
        i += 1;
        if !word.is_flag() {
            out.push(word.clone());
            continue;
        }
        let (Some(param), value) = ps_param(word, SLS_NAMES) else { continue };
        if param != "pattern" && !is_in(SLS_FILE, param) && !is_in(SLS_VALUE, param) {
            continue;
        }
        let value = value.map(Word::from).or_else(|| {
            i += 1;
            rest.get(i - 1).cloned()
        });
        given |= param == "pattern";
        if let Some(v) = value.filter(|v| !v.is_empty() && is_in(SLS_FILE, param)) {
            out.push(v);
        }
    }
    (out, given)
}

fn search_slash(rest: &[Word]) -> (Vec<Word>, bool) {
    let (mut out, mut given) = (vec![], false);
    for word in rest {
        if word.len() < 2 || !word.starts_with(['/', '-']) {
            out.push(word.clone());
            continue;
        }
        let text = cut(word, 1, word.len());
        let (key, value) = text.split_once(':').unwrap_or((text, ""));
        let key = key.to_lowercase();
        given |= is_in(&["c", "g"], &key);
        if is_in(&["g", "f"], &key) && !value.is_empty() {
            out.push(value.into());
        } else if key == "d" {
            out.extend(value.split(';').filter(|p| !p.is_empty()).map(Word::from));
        }
    }
    (out, given)
}

fn not_url(w: &Word) -> bool {
    re!(r"[a-z][a-z0-9+.-]*://", I).starts(w).is_none()
}

/// The words of a command that may name a file it reads.
pub fn path_words(name: &str, rest: &Args) -> Vec<Word> {
    let found = match name {
        "select-string" | "sls" => Some(search_ps(rest)),
        "findstr" => Some(search_slash(rest)),
        _ => search_opts(name).map(|spec| search_posix(&spec, rest)),
    };
    if let Some((out, given)) = found {
        return out.into_iter().skip(usize::from(!given)).filter(not_url).collect();
    }
    let rest = without_common(rest);
    let (mut out, mut i, with_value) = (vec![], 0, opts_with_value(name));
    while let Some(w) = rest.get(i) {
        i += 1;
        if !w.is_flag() {
            out.push(w.clone());
            continue;
        }
        if let Some(m) = re!(r"(?i)-(?:path|literalpath|lp|pspath|filepath):").starts(w).filter(|m| m.end() < w.len()) {
            out.push(cut(w, m.end(), w.len()).into());
        }
        i += usize::from(is_in(with_value, w));
    }
    let given = |a: &Word| {
        is_in(&["-e", "-f", "--regexp", "--file", "--expression"], a)
            || ["--regexp=", "--file=", "--expression="].iter().any(|s| a.starts_with(s))
            || re!("-[A-Za-z]*[ef]").is(a)
            || is_in(&["-pattern", "-literalpath", "-path"], &a.to_lowercase())
    };
    if is_in(PATTERN_FIRST, name) && !rest.iter().any(given) && !out.is_empty() {
        out.remove(0);
    }
    out.into_iter().filter(not_url).collect()
}

pub fn path_candidates(name: &str, rest: &Args) -> Vec<Word> {
    path_words(name, rest).iter().flat_map(Word::texts).chain(rest.piped.iter().cloned()).collect()
}

