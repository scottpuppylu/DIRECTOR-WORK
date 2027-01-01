//! The files a line writes: redirects, the verbs that write, the options that name an output.
use crate::cmds::{fd_dup, is_in, positional, redirect_word, run_scripts, simple_commands, without_common};
use crate::lex::{matching_end, ps_text, strip_heredocs};
use crate::paths::{arg_path, exists, fits, globs_match, is_abs, is_dir, rule_path};
use crate::tables::*;
use crate::word::{Args, Cmd, Shell, Word, nth};
use crate::world::{git, git_folders};
use rules::py::{at, cut, on};
use rules::re;
use rules::re::{I, S};

/// Where `>` leads, as the letters stand on the line.
pub fn redirect_targets(line: &str, shell: Shell) -> Vec<Word> {
    let (quotes, esc) = shell.marks();
    let line = match shell {
        Shell::Bash => strip_heredocs(line),
        Shell::Ps => ps_text(line),
        Shell::Cmd => line.to_owned(),
    };
    let line = line.as_str();
    let (mut out, mut quote, mut i): (Vec<Word>, Option<char>, usize) = (vec![], None, 0);
    while let Some(c) = at(line, i) {
        let wide = c.len_utf8();
        let skip = || at(line, i + wide).map_or(0, char::len_utf8);
        if quote == Some('\'') {
            if c == '\'' {
                quote = None;
            }
        } else if quote.is_some() {
            if c == '"' {
                quote = None;
            } else if c == esc {
                i += skip();
            } else if shell != Shell::Cmd && (c == '`' && shell == Shell::Bash || on(line, i, "$(")) {
                let end = matching_end(line, i + usize::from(c == '$'));
                out.extend(redirect_targets(cut(line, i + 2 - usize::from(c == '`'), end - 1), shell));
                i = end;
                continue;
            }
        } else if quotes.contains(c) {
            quote = Some(c);
        } else if c == esc {
            i += skip();
        } else if c == '>' {
            let back = i > 0 && cut(line, 0, i).ends_with(|p: char| p.is_ascii_digit() || p == '*');
            if let Some(dup) = fd_dup().at(line, i - usize::from(back)).filter(|d| d.end() > i) {
                i = dup.end();
                continue;
            }
            i += 1;
            while matches!(at(line, i), Some('>' | '|' | '&')) {
                i += 1;
            }
            let (word, end) = target_word(line, i, shell);
            out.push(word.into());
            i = end;
            continue;
        }
        i += wide;
    }
    out
}

fn target_word(line: &str, mut i: usize, shell: Shell) -> (String, usize) {
    let (quotes, esc) = shell.marks();
    while matches!(at(line, i), Some(' ' | '\t')) {
        i += 1;
    }
    let (mut word, mut quote): (String, Option<char>) = (String::new(), None);
    while let Some(c) = at(line, i) {
        let wide = c.len_utf8();
        let next = at(line, i + wide);
        if shell == Shell::Bash && quote != Some('\'') && (c == '`' || on(line, i, "$(") && !on(line, i, "$((")) {
            let end = matching_end(line, i + usize::from(c == '$'));
            word += cut(line, i, end);
            i = end;
            continue;
        }
        if let Some(q) = quote {
            if c == q {
                quote = None;
            } else if c == esc && q == '"' && next.is_some_and(|n| n == '"' || n == esc) {
                word.extend(next);
                i += next.map_or(0, char::len_utf8);
            } else {
                word.push(c);
            }
        } else if quotes.contains(c) {
            quote = Some(c);
        } else if let (true, Some(n)) = (c == esc, next.filter(|n| shell != Shell::Bash || " \t'\"\\;|&<>()".contains(*n))) {
            word.push(n);
            i += n.len_utf8();
        } else if " \t\r\n;|&<>()".contains(c) {
            break;
        } else {
            word.push(c);
        }
        i += wide;
    }
    (word, i)
}

/// The targets, and what the names in them stand for.
pub fn put_in_targets(targets: Vec<Word>, cmds: &[Cmd]) -> Vec<Word> {
    let mut out = targets.clone();
    for target in targets.iter().filter(|t| t.contains(['$', '`'])) {
        let (mut found, mut anywhere): (Vec<Word>, Vec<Word>) = (vec![], vec![]);
        for c in cmds {
            let mut before = c.name.as_str();
            for word in c.rest.iter() {
                for alt in &word.alts {
                    if word.s == target.s {
                        anywhere.push(alt.as_str().into());
                        if re!(REDIRECT_OP, S).is(before) {
                            found.push(alt.as_str().into());
                        }
                    } else if let Some((_, to)) = alt.rsplit_once('>').filter(|_| word.ends_with(&format!(">{}", target.s))) {
                        found.push(to.into());
                    }
                }
                before = word;
            }
        }
        out.extend(if found.is_empty() { anywhere } else { found });
    }
    out
}

/// Where the scripts inside the line write.
pub fn script_redirects(cmds: &[Cmd]) -> Vec<Word> {
    cmds.iter().flat_map(|c| run_scripts(&c.name, &c.rest)).flat_map(|(text, sh)| redirect_targets(&text, sh)).collect()
}

pub fn has_redirect(line: &str, shell: Shell) -> bool {
    !redirect_targets(line, shell).is_empty()
}

fn tree_outputs(rest: &[Word]) -> Vec<Word> {
    let (mut out, mut folders, mut rerun, mut depth, mut k, mut options) = (vec![], vec![], false, false, 0, true);
    while let Some(word) = rest.get(k) {
        k += 1;
        if options && *word == "--" {
            options = false;
        } else if options && word.starts_with("--") {
            k += usize::from(is_in(TREE_VALUE_LONG, word));
        } else if options && word.is_flag() {
            for c in word.chars().skip(1) {
                rerun |= c == 'R';
                depth |= c == 'L';
                if "LPIHTo".contains(c) {
                    out.extend(rest.get(k).filter(|_| c == 'o').cloned());
                    k += 1;
                }
            }
        } else {
            folders.push(word.s.as_str());
        }
    }
    if rerun && depth {
        let all = if folders.is_empty() { vec!["."] } else { folders };
        out.extend(all.iter().map(|f| Word::from(format!("{}/00Tree.html", Some(f.trim_end_matches(['/', '\\'])).filter(|t| !t.is_empty()).unwrap_or(f)))));
    }
    out
}

/// The short options of a program that take the output, take any value, take a number.
fn short_groups(name: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match name {
        "less" => Some(("oO", "kpPtT\"", "bhjxyz#D")),
        "sort" => Some(("o", "kStTy", "")),
        _ => None,
    }
}

fn short_outputs((outs, free, number): (&str, &str, &str), rest: &[Word]) -> Vec<Word> {
    let (mut out, mut k) = (vec![], 0);
    while let Some(word) = rest.get(k).filter(|w| **w != "--") {
        k += 1;
        if !word.is_flag() || word.starts_with("--") {
            continue;
        }
        let mut j = 1;
        while let Some(c) = at(word, j) {
            j += c.len_utf8();
            if outs.contains(c) || free.contains(c) {
                let mut value: Word = cut(word, j, word.len()).into();
                if value.is_empty() && k < rest.len() {
                    value = rest.get(k).cloned().unwrap_or_default();
                    k += 1;
                }
                if outs.contains(c) && !value.is_empty() {
                    out.push(value);
                }
                break;
            }
            if number.contains(c) {
                k += usize::from(j == word.len());
                let behind = cut(word, j, word.len());
                j += behind.len() - behind.trim_start_matches(|c: char| c.is_ascii_digit() || ".,+-".contains(c)).len();
            }
        }
    }
    out
}

/// The files `tree -o`, `less -o`, `sort -o` name.
pub fn option_outputs(name: &str, rest: &[Word]) -> Vec<Word> {
    let long: &[(&str, usize)] = match name {
        "tree" => &[],
        "less" => &[("--log-file", 5)],
        "sort" => &[("--output", 3)],
        _ => return vec![],
    };
    let mut out = short_groups(name).map_or_else(|| tree_outputs(rest), |g| short_outputs(g, rest));
    for (k, word) in rest.iter().enumerate() {
        let value = if name == "tree" && *word == "-o" {
            rest.get(k + 1).cloned()
        } else if name == "tree" && word.starts_with("-o") {
            Some(cut(word, 2, word.len()).into())
        } else if word.starts_with("--") {
            let (key, given) = word.split_once('=').map_or((word.s.as_str(), None), |(k, v)| (k, Some(v)));
            let fold = |t: &str| if name == "less" { t.to_lowercase() } else { t.to_owned() };
            long.iter().find(|(full, least)| key.chars().count() >= *least && full.starts_with(&fold(key))).and_then(|_| given.map(Word::from).or_else(|| rest.get(k + 1).cloned()))
        } else {
            None
        };
        out.extend(value.filter(|v| !v.is_empty()));
    }
    let mut seen: Vec<Word> = vec![];
    for w in out {
        if !seen.iter().any(|s| s.s == w.s) {
            seen.push(w);
        }
    }
    seen
}

fn in_place(name: &str, rest: &[Word]) -> bool {
    is_in(&["sed", "gsed", "perl"], name) && rest.iter().any(|a| re!(r"-[a-zA-Z]*i.*|--in-place.*").is(a))
}

pub fn writes_file(name: &str, rest: &[Word]) -> bool {
    is_in(WRITE_VERBS, name) || !option_outputs(name, rest).is_empty() || in_place(name, rest) || name == "git" && positional("git", rest).first().is_some_and(|w| is_in(GIT_WRITES, w))
}

/// `sed -i SCRIPT FILE`: the files.
fn edit_script_words(name: &str, rest: &[Word]) -> Vec<Word> {
    let (mut words, mut given, mut i) = (vec![], false, 0);
    let takes = if name == "perl" { re!(r"-[a-zA-Z]*[eE]") } else { re!(r"-[a-hj-zA-Z]*[ef]") };
    while let Some(word) = rest.get(i) {
        i += 1;
        if is_in(&["--expression", "--file"], word) || takes.is(word) {
            given = true;
            i += 1;
        } else if word.starts_with("--expression=") || word.starts_with("--file=") {
            given = true;
        } else if !word.is_flag() && !word.is_empty() {
            words.push(word.clone());
        }
    }
    words.into_iter().skip(usize::from(!given)).collect()
}

fn cmdlet_words(name: &str, rest: &[Word]) -> Vec<Word> {
    let (mut paths, mut places, mut item, mut i): (Vec<Word>, Vec<Word>, Option<&Word>, _) = (vec![], vec![], None, 0);
    while let Some(word) = rest.get(i) {
        let (low, value) = (word.to_lowercase(), rest.get(i + 1));
        i += 1;
        match value {
            Some(v) if is_in(PS_PATH_PARAMS, &low) => {
                paths.push(v.clone());
                i += 1;
            }
            Some(v) if low == "-name" => {
                item = Some(v);
                i += 1;
            }
            _ if is_in(PS_VALUE_PARAMS, &low) => i += 1,
            _ if word.is_flag() => {}
            _ => places.push(word.clone()),
        }
    }
    if is_in(FIRST_PATH_ONLY, name) {
        places.truncate(1);
    }
    paths.extend(places);
    match item {
        None => paths,
        Some(n) if paths.is_empty() => vec![n.clone()],
        Some(n) => paths.iter().map(|w| format!("{}/{}", w.trim_end_matches(['/', '\\']), n.s).into()).collect(),
    }
}

/// The files the words of a writing command name; for a copy only what it writes, its target first.
pub fn written_words(name: &str, rest: &Args, cwd: Option<&str>) -> Vec<Word> {
    if is_in(&["sed", "gsed", "perl"], name) {
        return edit_script_words(name, rest);
    }
    if is_in(&["tree", "less", "sort"], name) {
        return option_outputs(name, rest);
    }
    let rest = without_common(rest);
    let params = |a: &Word| {
        let low = a.to_lowercase();
        low == "-name" || is_in(PS_PATH_PARAMS, &low) || is_in(PS_VALUE_PARAMS, &low)
    };
    let copies = is_in(COPY_VERBS, name);
    if !copies && (name.contains('-') || is_in(FIRST_PATH_ONLY, name) || rest.iter().any(params)) {
        return cmdlet_words(name, &rest);
    }
    let words: Vec<&Word> = rest.iter().filter(|a| !a.starts_with('-')).collect();
    if !copies {
        return words.into_iter().cloned().collect();
    }
    let flag = rest.iter().position(|a| is_in(&["-destination", "-t", "--target-directory"], &a.to_lowercase())).and_then(|k| rest.get(k + 1));
    let (to, sources) = match (flag, words.split_last()) {
        (Some(to), _) => (to, words.iter().filter(|w| w.s != to.s).copied().collect::<Vec<_>>()),
        (None, Some((to, sources))) => (*to, sources.to_vec()),
        (None, None) => return vec![],
    };
    let mut out = vec![to.clone()];
    if to.ends_with(['/', '\\']) || is_dir(&arg_path(to, cwd)) {
        let base = to.trim_end_matches(['/', '\\']);
        out.extend(sources.iter().map(|s| Word::from(format!("{base}/{}", crate::paths::name_of(s.trim_end_matches(['/', '\\']))))));
    }
    out
}

/// The files of the check itself and the names they have.
#[derive(Default, Clone, Debug)]
pub struct Own {
    pub files: Vec<String>,
    pub names: Vec<String>,
    /// a file with one of these names is a copy of it, wherever it lies
    pub copies: Vec<String>,
}

impl Own {
    fn named(&self, word: &str) -> bool {
        let low = word.to_lowercase();
        self.names.iter().any(|n| low.contains(n))
    }
}

fn computed(w: &Word) -> bool {
    w.contains(['$', '`'])
}

/// The words of a writing command that could be a file of the check.
fn written_own(c: &Cmd, cmds: &[Cmd], own: &Own, cwd: Option<&str>) -> Vec<Word> {
    let words = || std::iter::once(Word::from(c.name.as_str())).chain(c.rest.iter().cloned()).collect::<Vec<_>>();
    let copies = is_in(COPY_VERBS, &c.name);
    if is_in(&["set-content", "sc", "add-content", "ac", "out-file"], &c.name) && !c.rest.iter().any(computed) {
        // what stands behind the path is what goes into it
        let to = written_words(&c.name, &c.rest, cwd);
        return if to.is_empty() { words() } else { to };
    }
    if c.name == "ln" || !copies && !is_in(&["sed", "gsed", "perl"], &c.name) || !option_outputs(&c.name, &c.rest).is_empty() {
        return words();
    }
    let kept: Vec<Word> = c.rest.iter().filter(|w| re!(r"[\d&]*>\S").starts(w).is_none()).cloned().collect();
    let written = written_words(&c.name, &kept.into(), cwd);
    if !copies {
        return if written.iter().any(computed) { words() } else { written };
    }
    let Some((to, behind)) = written.split_first() else { return words() };
    if c.rest.iter().any(computed) || !is_abs(to) && cmds.iter().any(|c| is_in(CD_WORDS, &c.name.to_lowercase())) {
        return words();
    }
    let counts = |p: String| own.files.contains(&p) || exists(&p) && git_folders(&crate::paths::dirname(&p)).0.is_some();
    std::iter::once(to.clone()).chain(behind.iter().filter(|w| counts(arg_path(w, cwd))).cloned()).collect()
}

/// Does the line write a file of the check?
pub fn self_write(cmds: &[Cmd], own: &Own, targets: &[Word], cwd: Option<&str>) -> bool {
    let named = |c: &Cmd| own.named(&c.name) || c.rest.iter().any(|w| own.named(w));
    let on_line = cmds.iter().any(named);
    if on_line && cmds.iter().any(|c| re!(DOTNET_WRITE, I).has(&c.name)) {
        return true;
    }
    if targets.iter().any(|t| if t.is_empty() { on_line } else { own.named(t) }) {
        return true;
    }
    for c in cmds {
        if named(c) && writes_file(&c.name, &c.rest) && written_own(c, cmds, own, cwd).iter().any(|w| own.named(w)) {
            return true;
        }
        let head = Word::from(c.name.as_str());
        let words: Vec<&Word> = std::iter::once(&head).chain(c.rest.iter()).collect();
        for (k, word) in words.iter().enumerate() {
            if !redirect_word(word) || word.quoted && re!(r"\s").has(word) {
                continue;
            }
            let to = word.rsplit('>').next().filter(|t| !t.is_empty()).or_else(|| words.get(k + 1).map(|w| w.s.as_str()));
            if to.map_or(on_line, |t| own.named(t)) {
                return true;
            }
        }
    }
    false
}

/// Does the line commit a changed file of the check?
pub fn commits_own(cmds: &[Cmd], own: &Own, cwd: Option<&str>) -> bool {
    let step = |c: &Cmd| if c.name == "git" { positional("git", &c.rest).into_iter().next().filter(|w| w == "add" || w == "commit") } else { None };
    if !cmds.iter().any(|c| step(c).as_deref() == Some("commit")) {
        return false;
    }
    let here = cwd.map_or_else(crate::paths::cwd, str::to_owned);
    let (mut folder, mut added): (Option<String>, Vec<&String>) = (Some(rule_path(&here, None)), vec![]);
    for c in cmds {
        if is_in(CD_WORDS, &c.name.to_lowercase()) {
            folder = c.rest.last().zip(folder.as_ref()).map(|(w, f)| arg_path(w, Some(f)));
        }
        let Some(step) = step(c) else { continue };
        let Some(place) = git_place(&c.rest, folder.as_deref()) else { continue };
        let top = git_folders(&place).0.filter(|_| is_dir(&place));
        let near: Vec<&String> = own.files.iter().filter(|g| top.is_some() && exists(g) && git_folders(&crate::paths::dirname(g)).0 == top).collect();
        if near.is_empty() {
            continue;
        }
        let behind = c.rest.iter().position(|w| w.to_lowercase() == step).map_or(0, |k| k + 1);
        let valued = re!(r"-[a-zA-Z]*[mFCct]|--(message|file|author|date|template|reuse-message|reedit-message|fixup|squash|trailer|cleanup)");
        let words: Vec<&Word> = c.rest.iter().enumerate().skip(behind).filter(|(k, _)| !(*k > behind && step == "commit" && valued.is(nth(&c.rest, k - 1)))).map(|(_, w)| w).collect();
        let named: Vec<String> = words.iter().filter(|w| !w.starts_with('-')).map(|w| arg_path(w, Some(&place))).collect();
        let all = words.iter().any(|w| re!(r"--all|--update|-[a-z]*[aA][a-zA-Z]*|-u").is(w)) && !(step == "add" && !named.is_empty());
        for g in near {
            let taken = all || named.iter().any(|p| g == p || g.starts_with(&format!("{}/", p.trim_end_matches('/'))) || fits(g, p));
            if step == "add" {
                if taken {
                    added.push(g);
                }
                continue;
            }
            let how: &[&str] = if taken || added.contains(&g) {
                &["status", "--porcelain"]
            } else if named.is_empty() {
                &["diff", "--cached", "--name-only"]
            } else {
                continue;
            };
            let said = git(&crate::paths::dirname(g), &[how, &["--", g]].concat());
            if matches!(said, Ok(Some(t)) if !t.is_empty()) {
                return true;
            }
        }
    }
    false
}

/// The folder a git command works in; None: known only when it runs.
pub fn git_place(rest: &[Word], folder: Option<&str>) -> Option<String> {
    let (mut i, mut folder) = (0, folder.map(str::to_owned));
    while let Some(w) = rest.get(i).filter(|w| w.starts_with('-')) {
        if let (true, Some(to)) = (*w == "-C", rest.get(i + 1)) {
            folder = folder.map(|f| arg_path(&to.texts().first().map_or_else(String::new, |t| t.s.clone()), Some(&f))).filter(|f| !f.contains(['$', '`']));
        } else if re!(r"--(?:git-dir|work-tree)(?:=|$)").starts(w).is_some() {
            folder = None;
        }
        i += if is_in(GIT_OPTS_WITH_VALUE, w) { 2 } else { 1 };
    }
    folder
}

/// Does the line write a file the globs name?
pub fn writes_to(globs: &[String], excepts: &[String], cmds: &[Cmd], targets: &[Word], cwd: Option<&str>, home: &str, line: &str) -> bool {
    let hit = |w: &str| !w.is_empty() && globs_match(globs, excepts, &arg_path(w, cwd), home);
    targets.iter().any(|t| hit(t))
        || re!(DOTNET_WRITE, I).has(line) && re!(LINE_WORD).all(line).iter().any(|m| hit(&[m.g(1), m.g(2), m.g(3)].concat()))
        || cmds.iter().any(|c| writes_file(&c.name, &c.rest) && written_words(&c.name, &c.rest, cwd).iter().flat_map(Word::texts).any(|a| hit(&a)))
}


pub fn line_commands(line: &str, shell: Shell) -> Vec<Cmd> {
    simple_commands(&crate::cmds::no_dups(line), shell)
}
