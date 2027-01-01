//! From a line to its words: quotes, escapes, `$NAME`, `$( )`, `{a,b}`, heredocs; bash, PowerShell and cmd.
use crate::cmds::{filter_files, find_paths, path_words, redirect_word, strip_wrappers};
use crate::word::{Shell, Values, Word, Words, command_name, has_any, nth};
use rules::py::{self, at, cut, find, on};
use rules::re;
use rules::re::{A, I, S};

const BRACE_OPEN: char = '\u{e000}';
const BRACE_COMMA: char = '\u{e001}';
const BRACE_CLOSE: char = '\u{e002}';
const REF_BARE: char = '\u{e003}';
const REF_QUOTED: char = '\u{e004}';
const REF_MID: char = '\u{e005}';
const REF_END: char = '\u{e006}';
const DYN: char = '\u{e007}';
const PS_COMMA: char = '\u{e008}';
/// an unquoted back stroke of bash before a character it does not change
const ESCAPED: char = '\u{e009}';

fn marks(c: char) -> bool {
    (BRACE_OPEN..=ESCAPED).contains(&c)
}

fn reference() -> &'static rules::Re {
    re!("([\u{e003}\u{e004}])([^\u{e005}]*)\u{e005}([^\u{e006}]*)\u{e006}")
}

/// A here-string of PowerShell that starts at `i`: its text, and the place behind it.
pub fn ps_here_end(line: &str, i: usize) -> Option<(String, usize)> {
    let m = re!("@(['\"])[ \\t]*\\r?\\n").at(line, i)?;
    let end = find(line, &format!("\n{}@", m.g(1)), m.end() - 1)?;
    let text = if end >= m.end() { cut(line, m.end(), end).trim_end_matches('\r') } else { "" };
    Some((text.to_owned(), end + 3))
}

/// The place behind a comment of PowerShell that starts at `i`.
pub fn ps_comment_end(line: &str, i: usize) -> Option<usize> {
    let before = line.get(..i)?;
    if i > 0 && !before.ends_with([' ', '\t', '\r', '\n', ';', '|', '(', '{']) || before.get(before.rfind('\n').map_or(0, |n| n + 1)..)?.contains("--%") {
        return None;
    }
    if on(line, i, "<#") {
        return Some(find(line, "#>", i).map_or(line.len(), |e| e + 2));
    }
    on(line, i, "#").then(|| find(line, "\n", i).unwrap_or(line.len()))
}

/// The line with its here-strings as plain strings, without comments, and `[IO.File]::Delete(..)` as the command it is.
pub fn ps_text(line: &str) -> String {
    if !["@'", "@\"", "#", "::", "@("].iter().any(|s| line.contains(s)) {
        return line.to_owned();
    }
    let (mut out, mut quote, mut i) = (String::new(), None, 0);
    while let Some(c) = at(line, i) {
        if quote.is_some() || c == '`' {
            let mut step = c.len_utf8();
            if c == '`' && quote != Some('\'') {
                step += at(line, i + 1).map_or(0, char::len_utf8);
            }
            if Some(c) == quote {
                quote = None;
            }
            out += cut(line, i, i + step);
            i += step;
            continue;
        }
        if c == '@' {
            if let Some((text, end)) = ps_here_end(line, i) {
                let q = at(line, i + 1).unwrap_or('"');
                out.push(q);
                if q == '\'' {
                    out += &text.replace('\'', "''");
                } else {
                    out += &re!("(`.)|\"", S).sub(&text, |m| m.get(1).filter(|t| !t.is_empty()).unwrap_or("`\"").to_owned());
                }
                out.push(q);
                i = end;
                continue;
            }
        }
        if let Some(end) = matches!(c, '#' | '<').then(|| ps_comment_end(line, i)).flatten() {
            i = end;
            continue;
        }
        let gone = match c {
            '[' => net_delete(line, i),
            '@' => started_with(line, i, &out),
            _ => None,
        };
        if let Some((text, end)) = gone {
            out += &text;
            i = end;
            continue;
        }
        if matches!(c, '\'' | '"') {
            quote = Some(c);
        }
        out.push(c);
        i += c.len_utf8();
    }
    out
}

fn net_delete(line: &str, i: usize) -> Option<(String, usize)> {
    let found = re!(r"\[\s*(?:system\.)?io\.(file|directory)\s*\]\s*::\s*delete\s*\(", I).at(line, i)?;
    let (mut depth, mut quote, mut k) = (1i32, None, found.end());
    while let Some(c) = at(line, k).filter(|_| depth != 0) {
        if c == '`' && quote != Some('\'') {
            k += 1 + at(line, k + 1).map_or(1, char::len_utf8);
            continue;
        } else if quote.is_some() {
            if quote == Some(c) {
                quote = None;
            }
        } else if matches!(c, '\'' | '"') {
            quote = Some(c);
        } else {
            depth += i32::from(c == '(') - i32::from(c == ')');
        }
        k += c.len_utf8();
    }
    let given = py::strip(cut(line, found.end(), k - usize::from(depth == 0)));
    let whole = re!(r"(.*),\s*\$?(?:true|false|0|1)", S | I).full(given);
    let given = whole.as_ref().map_or(given, |m| py::strip(m.g(1)));
    let simple = re!("'[^']*'|\"[^\"]*\"|\\$[\\w:]+").is(given);
    let folder = found.g(1).eq_ignore_ascii_case("directory");
    let given = if simple { given.to_owned() } else { format!("({given})") };
    Some((format!("; Remove-Item {given}{}", if folder { " -Recurse" } else { "" }), k.min(line.len())))
}

/// `@('a', 'b')`: a list of plain texts.
pub fn ps_list() -> &'static rules::Re {
    re!(crate::tables::PS_LIST)
}

/// The list behind `-ArgumentList`, written as `'a','b'`.
fn started_with(line: &str, i: usize, before: &str) -> Option<(String, usize)> {
    let tail: String = before.chars().rev().take(20).collect::<Vec<_>>().into_iter().rev().collect();
    let found = re!(r"(?i)\s-a[a-z]*[\s:]\s*$").search(&tail).and_then(|_| ps_list().at(line, i))?;
    Some((re!("(['\"])\\s*,\\s*(?=['\"])").sub(py::strip(found.g(1)), |m| format!("{},", m.g(1))), found.end()))
}

/// The place behind the `)` or the back stroke that closes what opens at `i`.
pub fn matching_end(line: &str, i: usize) -> usize {
    if on(line, i, "`") {
        return find(line, "`", i + 1).map_or(line.len(), |e| e + 1);
    }
    let mut depth = 0i32;
    for (k, b) in line.bytes().enumerate().skip(i) {
        depth += i32::from(b == b'(') - i32::from(b == b')');
        if depth == 0 && line.is_char_boundary(k + 1) {
            return k + 1;
        }
    }
    line.len()
}

/// Where the heredoc's last line begins, and the place behind it.
pub fn heredoc_end(line: &str, start: usize, delim: &str, tabs: bool) -> Option<(usize, usize)> {
    let mut i = start;
    while i <= line.len() {
        let nl = find(line, "\n", i);
        let one = cut(line, i, nl.unwrap_or(line.len())).trim_end_matches('\r');
        if (if tabs { one.trim_start_matches('\t') } else { one }) == delim {
            return Some((i, nl.map_or(line.len(), |n| n + 1)));
        }
        i = nl? + 1;
    }
    None
}

/// The scripts in `$( )` and back strokes of a text in which they run.
pub fn substitutions(body: &str) -> Vec<String> {
    let (mut found, mut i) = (vec![], 0);
    while let Some(c) = at(body, i) {
        if c == '\\' {
            i += 1 + at(body, i + 1).map_or(1, char::len_utf8);
        } else if c == '`' || on(body, i, "$(") {
            let end = matching_end(body, i + usize::from(c == '$'));
            found.push(cut(body, i + 2 - usize::from(c == '`'), end - 1).to_owned());
            i = end;
        } else {
            i += c.len_utf8();
        }
    }
    found
}

struct Pending {
    slot: usize,
    delim: String,
    tabs: bool,
    open: bool,
}

/// The line without the text of its heredocs; what runs inside them stays.
pub fn strip_heredocs(line: &str) -> String {
    if !line.contains("<<") {
        return line.to_owned();
    }
    let (mut out, mut pending, mut quote, mut i): (Vec<String>, Vec<Pending>, _, _) = (vec![], vec![], None, 0);
    while let Some(c) = at(line, i) {
        let two = c.len_utf8() + at(line, i + c.len_utf8()).map_or(0, char::len_utf8);
        if quote == Some('\'') {
            if c == '\'' {
                quote = None;
            }
        } else if c == '\\' {
            out.push(cut(line, i, i + two).to_owned());
            i += two;
            continue;
        } else if quote.is_some() {
            if c == '"' {
                quote = None;
            }
        } else if matches!(c, '\'' | '"') {
            quote = Some(c);
        } else if on(line, i, "<<") && !on(line, i, "<<<") && !line.get(..i).is_some_and(|b| b.ends_with('<')) {
            if let Some(m) = re!(r#"<<(-?)[ \t]*(?:'([^'\n]*)'|"([^"\n]*)"|\\([^\s;&|<>()'"]+)|([^\s;&|<>()'"]+))"#).at(line, i) {
                let delim = (2..6).find_map(|k| m.get(k)).unwrap_or("").to_owned();
                pending.push(Pending { slot: out.len(), delim, tabs: m.g(1) == "-", open: m.get(5).is_some() });
                out.push(m.whole().to_owned());
                i = m.end();
                continue;
            }
        } else if c == '\n' && !pending.is_empty() {
            out.push("\n".into());
            let (mut here, mut extra) = (i + 1, vec![]);
            for p in &pending {
                let Some((last, behind)) = heredoc_end(line, here, &p.delim, p.tabs) else { return line.to_owned() };
                if p.open {
                    extra.extend(substitutions(cut(line, here, last)));
                }
                here = behind;
            }
            for p in pending.drain(..) {
                if let Some(slot) = out.get_mut(p.slot) {
                    slot.clear();
                }
            }
            out.extend(extra.into_iter().map(|x| x + "\n"));
            i = here;
            continue;
        }
        out.push(c.to_string());
        i += c.len_utf8();
    }
    if pending.is_empty() { out.concat() } else { line.to_owned() }
}

/// `{a..z}`; Err: too many.
fn brace_range(inner: &str) -> Result<Option<Vec<String>>, ()> {
    let Some(m) = re!(r"(-?\d+)\.\.(-?\d+)(?:\.\.(-?\d+))?").full(inner).or_else(|| re!(r"([A-Za-z])\.\.([A-Za-z])(?:\.\.(-?\d+))?").full(inner)) else {
        return Ok(None);
    };
    let digits = m.g(1).ends_with(|c: char| !c.is_ascii_alphabetic());
    let end = |t: &str| if digits { digits_of(t) } else { t.chars().next().map(|c| i128::from(u32::from(c))) };
    let (Some(a), Some(b)) = (end(m.g(1)), end(m.g(2))) else { return Err(()) };
    let step = m.get(3).map_or(Some(1), digits_of).ok_or(())?.abs().max(1);
    if (b - a).abs() / step + 1 > 64 {
        return Err(());
    }
    let n = (b - a).abs() / step;
    Ok(Some((0..=n).map(|k| a + k * step * (b - a).signum()).map(|x| if digits { x.to_string() } else { u32::try_from(x).ok().and_then(char::from_u32).unwrap_or(' ').to_string() }).collect()))
}

fn digits_of(t: &str) -> Option<i128> {
    t.parse().ok().filter(|n: &i128| n.abs() < 1 << 100)
}

fn brace_items(text: &str, limit: usize) -> Result<Vec<String>, ()> {
    let Some(start) = text.find(BRACE_OPEN) else { return Ok(vec![text.to_owned()]) };
    let wide = BRACE_OPEN.len_utf8();
    let (mut depth, mut commas, mut end) = (0, vec![], None);
    for (k, c) in text.char_indices().skip_while(|(k, _)| *k < start) {
        match c {
            BRACE_OPEN => depth += 1,
            BRACE_CLOSE => {
                depth -= 1;
                if depth == 0 {
                    end = Some(k);
                    break;
                }
            }
            BRACE_COMMA if depth == 1 => commas.push(k),
            _ => {}
        }
    }
    let head = cut(text, 0, start);
    let Some(end) = end else {
        return Ok(brace_items(cut(text, start + wide, text.len()), limit)?.into_iter().map(|t| format!("{head}{{{t}")).collect());
    };
    let (inner, suffix) = (cut(text, start + wide, end), brace_items(cut(text, end + wide, text.len()), limit)?);
    let mut middles = vec![];
    if commas.is_empty() {
        match brace_range(inner)? {
            Some(found) => middles = found,
            None => middles.extend(brace_items(inner, limit)?.into_iter().map(|x| format!("{{{x}}}"))),
        }
    } else {
        let mut from = start + wide;
        for to in commas.into_iter().chain([end]) {
            middles.extend(brace_items(cut(text, from, to), limit)?);
            from = to + wide;
        }
    }
    let out: Vec<String> = middles.iter().flat_map(|m| suffix.iter().map(move |t| format!("{head}{m}{t}"))).collect();
    if out.len() > limit { Err(()) } else { Ok(out) }
}

fn ref_alts(piece: &str, values: &Values, limit: usize) -> Vec<String> {
    let (mut combos, mut pos) = (vec![(String::new(), false)], 0);
    for m in reference().all(piece) {
        let known = values.get(m.g(3)).and_then(Option::as_ref).filter(|v| !v.is_empty());
        let options = known.cloned().unwrap_or_else(|| vec![m.g(2).to_owned()]);
        let split = m.g(1).starts_with(REF_BARE) && known.is_some();
        let between = cut(piece, pos, m.start());
        combos = combos.iter().flat_map(|(t, c)| options.iter().map(move |o| (format!("{t}{between}{o}"), *c || split))).take(limit).collect();
        pos = m.end();
    }
    let mut out = vec![];
    for (mut text, split) in combos {
        text += cut(piece, pos, piece.len());
        if split { out.extend(py::split(&text).into_iter().map(str::to_owned)) } else { out.push(text) }
    }
    out.truncate(limit);
    out
}

fn expand_word(text: &str, quoted: bool, values: &Values, shell: Shell) -> Vec<Word> {
    let dynamic = text.contains(DYN);
    let text = text.replace(DYN, "");
    let pieces = if shell == Shell::Bash && text.contains(BRACE_OPEN) { brace_items(&text, 64).unwrap_or_else(|()| vec![text.clone()]) } else { vec![text] };
    let mut out = vec![];
    for piece in pieces {
        let piece = piece.replace(BRACE_OPEN, "{").replace(BRACE_COMMA, ",").replace(BRACE_CLOSE, "}");
        let shown = |t: &str| reference().sub(t, |m| m.g(2).to_owned());
        let bare = piece.contains(ESCAPED).then(|| shown(&piece.replace(ESCAPED, "")));
        let piece = piece.replace(ESCAPED, "\\");
        let refs = reference().all(&piece);
        let mut word = Word { s: shown(&piece).replace(PS_COMMA, ","), quoted, dynamic, bare, ..Word::default() };
        word.unknown = dynamic || refs.iter().any(|m| values.get(m.g(3)).is_some_and(Option::is_none));
        if !refs.is_empty() || piece.contains(PS_COMMA) {
            let mut alts = ref_alts(&piece, values, 64);
            if shell == Shell::Ps {
                alts = alts.iter().flat_map(|a| a.split(PS_COMMA).map(str::to_owned)).collect();
            }
            if alts != [word.s.as_str()] {
                word.alts = alts;
            }
        }
        out.push(word);
    }
    out
}

fn texts(w: &Word) -> Vec<String> {
    if w.alts.is_empty() { vec![w.s.clone()] } else { w.alts.clone() }
}

fn bash_name() -> &'static rules::Re {
    re!(r"[A-Za-z_]\w*")
}

/// What a command of settings leaves behind: NAME=x, for, read, $x = 'y'.
fn set_values(words: &[Word], values: &mut Values, shell: Shell, is_cut: bool) {
    if shell == Shell::Ps {
        let Some(m) = words.first().and_then(|w| re!(r"\$(?:\{([^}]*)\}|((?:[A-Za-z]\w*:)?[A-Za-z_]\w*))(?:=(.*))?", S).full(w)) else { return };
        let key = m.get(1).filter(|k| !k.is_empty()).unwrap_or(m.g(2)).to_lowercase();
        if m.get(3).is_none() && words.len() >= 2 && nth(words, 1).to_lowercase() == "in" {
            let items = crate::word::from(words, 2);
            let listed = !items.is_empty() && items.iter().all(|w| (w.quoted || !w.alts.is_empty()) && !w.unknown);
            values.insert(key, listed.then(|| items.iter().flat_map(texts).filter(|a| !a.is_empty()).collect()));
        } else if let (Some(v), 1) = (m.get(3), words.len()) {
            values.insert(key, words.first().filter(|w| !w.unknown && w.quoted).map(|_| vec![v.to_owned()]));
        } else if words.len() >= 2 && ["=", "+=", "-=", "*=", "/=", "??="].contains(&nth(words, 1)) {
            let value = words.get(2).filter(|w| words.len() == 3 && nth(words, 1) == "=" && w.quoted && !w.unknown);
            values.insert(key, value.map(texts));
        }
        return;
    }
    if shell != Shell::Bash {
        return;
    }
    let mut words: Vec<&Word> = words.iter().skip_while(|w| crate::tables::KEYWORD_HEADS.contains(&w.s.as_str())).collect();
    if words.first().is_some_and(|w| ["export", "declare", "local", "readonly", "typeset"].contains(&w.s.as_str())) {
        words = words.into_iter().skip(1).filter(|w| !w.starts_with('-')).collect();
    }
    let Some(head) = words.first() else { return };
    if head.s == "for" {
        if let Some(name) = words.get(1).filter(|w| bash_name().is(w)) {
            let items = words.get(3..).unwrap_or(&[]);
            let listed = words.get(2).is_some_and(|w| w.s == "in") && !is_cut && !items.iter().any(|w| w.unknown);
            values.insert(name.s.clone(), listed.then(|| items.iter().flat_map(|w| texts(w)).collect()));
        }
    } else if head.s == "read" {
        for w in words.iter().skip(1).filter(|w| bash_name().is(w)) {
            values.insert(w.s.clone(), None);
        }
    } else if words.iter().all(|w| re!(r"[A-Za-z_]\w*=.*", S).is(w)) {
        for (k, w) in words.iter().enumerate() {
            let name = w.split('=').next().unwrap_or("").to_owned();
            let unknown = w.unknown || is_cut && k + 1 == words.len();
            values.insert(name, (!unknown).then(|| texts(w).into_iter().map(|a| a.split_once('=').map(|(_, v)| v.to_owned()).unwrap_or(a)).collect()));
        }
    }
}

/// `$NAME` or `${ }` at `i`: what stands for it, the place behind it, the scripts inside it.
fn ref_at(line: &str, i: usize, shell: Shell, quoted: bool) -> Option<(String, usize, Vec<String>)> {
    if shell == Shell::Cmd || !on(line, i, "$") {
        return None;
    }
    let kind = if shell == Shell::Bash && !quoted { REF_BARE } else { REF_QUOTED };
    let made = |text: &str, key: &str| format!("{kind}{text}{REF_MID}{key}{REF_END}");
    if on(line, i, "${") {
        let (mut depth, mut j) = (0i32, i + 1);
        loop {
            let c = at(line, j)?;
            depth += i32::from(c == '{') - i32::from(c == '}');
            if depth == 0 {
                break;
            }
            j += c.len_utf8();
        }
        let (inner, whole) = (cut(line, i + 2, j), cut(line, i, j + 1));
        if shell == Shell::Ps {
            return Some((made(whole, &inner.to_lowercase()), j + 1, vec![]));
        }
        if bash_name().is(inner) || re!(r"\d+|[@*]").is(inner) {
            return Some((made(whole, inner), j + 1, vec![]));
        }
        return Some((whole.to_owned(), j + 1, substitutions(inner)));
    }
    let m = if shell == Shell::Bash { bash_name() } else { re!(r"(?:[A-Za-z]\w*:)?[A-Za-z_]\w*") }.at(line, i + 1);
    let Some(m) = m else {
        let key = at(line, i + 1).filter(|c| shell == Shell::Bash && "0123456789@*".contains(*c))?.to_string();
        return Some((made(&format!("${key}"), &key), i + 2, vec![]));
    };
    let key = if shell == Shell::Bash { m.whole().to_owned() } else { m.whole().to_lowercase() };
    Some((made(&format!("${}", m.whole()), &key), m.end(), vec![]))
}

/// `$'...'`: its text, and the place behind it.
pub fn ansi_c(line: &str, i: usize) -> (String, usize) {
    let (mut out, mut j) = (String::new(), i + 2);
    while let Some(c) = at(line, j).filter(|c| *c != '\'') {
        if let Some(next) = at(line, j + 1).filter(|_| c == '\\') {
            let plain = match next {
                'n' => Some('\n'),
                't' => Some('\t'),
                'r' => Some('\r'),
                'a' => Some('\u{7}'),
                'b' => Some('\u{8}'),
                'e' | 'E' => Some('\u{1b}'),
                'f' => Some('\u{c}'),
                'v' => Some('\u{b}'),
                '\\' | '\'' | '"' | '?' => Some(next),
                _ => None,
            };
            if let Some(p) = plain {
                out.push(p);
                j += 2;
                continue;
            }
            if let Some(code) = re!(r"x([0-9A-Fa-f]{1,2})|u([0-9A-Fa-f]{1,4})|U([0-9A-Fa-f]{1,8})|([0-7]{1,3})").at(line, j + 1) {
                let value = u32::from_str_radix(code.first_group().unwrap_or("0"), if code.get(4).is_some() { 8 } else { 16 }).unwrap_or(u32::MAX);
                out.extend(char::from_u32(value));
                j = code.end();
                continue;
            }
        }
        out.push(c);
        j += c.len_utf8();
    }
    (out.chars().filter(|c| !marks(*c)).collect(), j + 1)
}

pub type Piece = (String, Words);

struct Lexer<'v> {
    shell: Shell,
    values: &'v mut Values,
    word: Option<String>,
    quoted: bool,
    depth: usize,
    plain: usize,
    before: String,
    words: Vec<Word>,
    out: Vec<Piece>,
    top: Vec<Piece>,
}

impl Lexer<'_> {
    fn add(&mut self, part: &str) {
        self.word.get_or_insert_default().push_str(part);
    }
    fn add_char(&mut self, c: char) {
        self.word.get_or_insert_default().push(c);
    }
    fn end_word(&mut self) {
        if let Some(text) = self.word.take() {
            let mut made = expand_word(&text, self.quoted, self.values, self.shell);
            if self.plain > 0 {
                for w in &mut made {
                    w.plain = !w.unknown && w.s.matches('$').count() == self.plain;
                }
            }
            self.words.append(&mut made);
        }
        (self.quoted, self.depth, self.plain) = (false, 0, 0);
    }
    fn end_command(&mut self, sep: &str) {
        self.end_word();
        if !self.words.is_empty() {
            set_values(&self.words, self.values, self.shell, matches!(sep, "$(" | "`" | "("));
            let one = (std::mem::replace(&mut self.before, sep.to_owned()), Words { w: std::mem::take(&mut self.words), depth: 0 });
            self.top.push(one.clone());
            self.out.push(one);
        } else if !matches!(sep, "(" | "{" | "$(") {
            self.before = sep.to_owned();
        }
    }
    fn nest(&mut self, found: Vec<Piece>) {
        self.out.extend(found.into_iter().enumerate().map(|(k, (b, w))| (if k == 0 { "$(".to_owned() } else { b }, Words { depth: w.depth + 1, ..w })));
    }
    fn inner_commands(&mut self, script: &str) {
        let (found, _) = lex(script, self.shell, self.values);
        self.nest(found);
    }
    /// What `$( )` of bash stands for, when the line itself says it.
    fn substitution(&mut self, script: &str, kind: char, text: &str) -> String {
        let (found, own) = lex(script, self.shell, &mut self.values.clone());
        self.nest(found);
        let Some(out) = static_output(&own, self.shell) else { return DYN.to_string() };
        let key = format!("$({}", self.values.keys().filter(|k| k.starts_with("$(")).count()) + ")";
        self.values.insert(key.clone(), Some(out));
        format!("{kind}{text}{REF_MID}{key}{REF_END}")
    }
}

/// Every command of a line with the separator before it, those in `$( )` too; what the line sets is put in `values`.
pub fn parse_seps(line: &str, shell: Shell, values: &mut Values) -> Vec<Piece> {
    lex(line, shell, values).0
}

/// The commands of the line itself only, without those in `$( )`.
pub fn parse_top(line: &str, shell: Shell, values: &mut Values) -> Vec<Piece> {
    lex(line, shell, values).1
}

/// As `parse_seps`, and a second list with the commands of the line itself only.
fn lex(line: &str, shell: Shell, values: &mut Values) -> (Vec<Piece>, Vec<Piece>) {
    let (quotes, esc) = shell.marks();
    let line = match shell {
        Shell::Bash => strip_heredocs(line),
        Shell::Ps => ps_text(line),
        Shell::Cmd => line.to_owned(),
    };
    let line = line.as_str();
    let bash = shell == Shell::Bash;
    let separators: &[&str] = if bash { &["&&", "||", "$(", ";", "|", "&", "\n", "(", ")", "{", "}", "`"] } else { &["&&", "||", "$(", ";", "|", "&", "\n", "(", ")", "{", "}"] };
    let mut x = Lexer { shell, values, word: None, quoted: false, depth: 0, plain: 0, before: String::new(), words: vec![], out: vec![], top: vec![] };
    let (mut quote, mut i) = (None, 0);
    while let Some(c) = at(line, i) {
        let wide = c.len_utf8();
        let nxt = at(line, i + wide);
        let script = on(line, i, "$(");
        if quote == Some('\'') {
            if c == '\'' {
                quote = None;
            } else {
                x.add_char(c);
                x.plain += usize::from(c == '$');
            }
        } else if quote.is_some() {
            if c == '"' {
                quote = None;
            } else if let Some(n) = nxt.filter(|n| c == esc && (matches!(n, '"' | '`' | '$') || *n == esc)) {
                x.add_char(n);
                x.plain += usize::from(n == '$');
                i += n.len_utf8();
            } else if shell != Shell::Cmd && (c == '`' && bash || script) {
                let end = matching_end(line, i + usize::from(c == '$'));
                let inner = cut(line, i + 2 - usize::from(c == '`'), end - 1);
                if bash {
                    let text = x.substitution(inner, REF_QUOTED, cut(line, i, end));
                    x.add(&text);
                } else {
                    x.inner_commands(inner);
                    x.add_char(DYN);
                }
                i = end;
                continue;
            } else if let Some((text, end, scripts)) = (c == '$' && !script).then(|| ref_at(line, i, shell, true)).flatten() {
                x.add(&text);
                for s in scripts {
                    x.inner_commands(&s);
                }
                i = end;
                continue;
            } else {
                x.add_char(c);
            }
        } else if quotes.contains(c) {
            quote = Some(c);
            x.quoted = true;
            x.add("");
        } else if bash && c == esc && re!(r"\r?\n").at(line, i + 1).is_some() {
            i += 2 + usize::from(nxt == Some('\r'));
            continue;
        } else if let Some(n) = nxt.filter(|n| c == esc && (!bash || " \t'\"\\&|$(;\n){}`".contains(*n))) {
            x.add_char(n);
            i += n.len_utf8();
        } else if bash && c == esc && nxt.is_some() {
            x.add_char(ESCAPED);
        } else if bash && (c == '`' || script && !on(line, i, "$((")) {
            let end = matching_end(line, i + usize::from(c == '$'));
            let text = x.substitution(cut(line, i + 2 - usize::from(c == '`'), end - 1), REF_BARE, cut(line, i, end));
            x.add(&text);
            i = end;
            continue;
        } else if shell == Shell::Ps && !x.words.is_empty() && x.word.is_none() && (c == '(' || script) {
            x.add_char(DYN);
            x.end_command(if c == '$' { "$(" } else { "(" });
            i += 1 + usize::from(c == '$');
            continue;
        } else if bash && c == '$' && nxt == Some('\'') {
            let (text, end) = ansi_c(line, i);
            x.quoted = true;
            x.add(&text);
            i = end;
            continue;
        } else if bash && c == '$' && nxt == Some('"') {
            i += 1;
            continue;
        } else if let Some(ifs) = (bash && c == '$' && re!(r"\w+\+?=").starts(x.word.as_deref().unwrap_or("")).is_none())
            .then(|| re!(r"\$(?:IFS(?!\w)|\{IFS(?:(?:[%#/]|:(?![-+=?]))[^{}]*)?\})", A).at(line, i))
            .flatten()
        {
            x.end_word();
            i = ifs.end();
            if let Some(m) = re!(r"\$(?:([1-9@*])|\{([1-9@*])\})").at(line, i).filter(|m| !x.values.contains_key(m.first_group().unwrap_or(""))) {
                i = m.end();
            }
            continue;
        } else if let Some((text, end, scripts)) = (c == '$' && !script).then(|| ref_at(line, i, shell, false)).flatten() {
            i = end;
            x.add(&text);
            for s in scripts {
                x.inner_commands(&s);
            }
            continue;
        } else if bash && c == '{' && !(x.word.is_none() && nxt.is_none_or(|n| " \t\r\n".contains(n))) {
            x.add_char(BRACE_OPEN);
            x.depth += 1;
        } else if bash && c == ',' && x.depth > 0 {
            x.add_char(BRACE_COMMA);
        } else if bash && c == '}' && x.depth > 0 {
            x.add_char(BRACE_CLOSE);
            x.depth -= 1;
        } else if bash && c == '}' && !(x.word.is_none() && nxt.is_none_or(|n| " \t\r\n;&|)".contains(n))) {
            x.add_char('}');
        } else if shell == Shell::Ps && c == ',' {
            x.add_char(PS_COMMA);
        } else if matches!(c, ' ' | '\t' | '\r') {
            x.end_word();
        } else if let Some(sep) = separators.iter().find(|s| on(line, i, s)) {
            x.end_command(sep);
            i += sep.len();
            continue;
        } else {
            x.add_char(c);
        }
        i += wide;
    }
    x.end_command("");
    (x.out, x.top)
}

/// The commands of a line without their separators.
pub fn parse(line: &str, shell: Shell) -> Vec<Words> {
    parse_seps(line, shell, &mut Values::new()).into_iter().map(|(_, w)| w).collect()
}

/// The options with a value of the filters that only choose or order lines.
fn output_filter(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "head" | "tail" => &["-n", "-c", "--lines", "--bytes"],
        "sort" => &["-k", "-t", "-S", "-T", "--key", "--field-separator"],
        "uniq" => &["-f", "-s", "-w"],
        "shuf" => &["-n", "--head-count"],
        "tac" | "cat" | "grep" | "egrep" | "fgrep" => &[],
        _ => return None,
    })
}

/// What a `$( )` prints, when the line itself says it.
fn static_output(found: &[Piece], shell: Shell) -> Option<Vec<String>> {
    if shell != Shell::Bash || found.is_empty() {
        return None;
    }
    let mut out = None;
    for (k, (before, words)) in found.iter().enumerate() {
        let (args, wrappers) = strip_wrappers(&words.w, shell);
        let (head, rest) = args.split_first()?;
        if !wrappers.is_empty() || args.iter().any(|w| w.unknown || !w.quoted && redirect_word(w)) {
            return None;
        }
        let name = command_name(head);
        if k == 0 {
            out = Some(output_of(&name, rest)?);
        } else if before != "|" || filter_files(&name, rest, output_filter(&name)?) {
            return None;
        }
    }
    out
}

fn output_of(name: &str, rest: &[Word]) -> Option<Vec<String>> {
    match name {
        "echo" => {
            let mut combos: Vec<Vec<String>> = vec![vec![]];
            for w in rest.iter().skip_while(|w| re!("-[neE]+").is(w)) {
                let t = texts(w);
                combos = combos.iter().flat_map(|c| t.iter().map(move |a| [c.as_slice(), std::slice::from_ref(a)].concat())).take(64).collect();
            }
            Some(combos.into_iter().map(|c| c.join(" ")).collect())
        }
        "printf" => rest.iter().all(|w| w.alts.len() < 2).then(|| printf_output(rest)).flatten(),
        "pwd" => Some(vec![".".into()]),
        "readlink" if !rest.iter().any(|w| re!(r"-[a-z]*[fem][a-z]*|--canonicalize\S*").is(w)) => None,
        "ls" | "dir" | "find" | "realpath" | "readlink" | "cygpath" => {
            let paths: Vec<String> = if name == "find" { find_paths(rest).into_iter().map(|w| w.s).collect() } else { path_words(name, &rest.into()).iter().flat_map(texts).collect() };
            (!paths.is_empty()).then_some(paths)
        }
        "dirname" | "basename" => {
            let words: Vec<String> = rest.iter().filter(|w| !w.starts_with('-')).flat_map(texts).collect();
            if words.is_empty() {
                return None;
            }
            let clean = |w: &String| w.replace('\\', "/").trim_end_matches('/').to_owned();
            if name == "dirname" {
                return Some(words.iter().map(|w| Some(crate::paths::dirname(&clean(w))).filter(|d| !d.is_empty()).unwrap_or(".".into())).collect());
            }
            let (mut words, mut suffix) = (words, rest.iter().position(|w| w == "-s").and_then(|k| rest.get(k + 1)).map(|w| w.s.clone()));
            if suffix.is_none() && !has_any(rest, &["-a", "--multiple"]) && words.len() == 2 {
                suffix = words.pop();
            }
            let last = |w: &String| clean(w).rsplit('/').next().unwrap_or("").to_owned();
            Some(words.iter().map(last).map(|n| suffix.as_ref().filter(|s| !s.is_empty() && n != **s).and_then(|s| n.strip_suffix(s.as_str())).map_or(n.clone(), str::to_owned)).collect())
        }
        _ => None,
    }
}

fn printf_output(words: &[Word]) -> Option<Vec<String>> {
    let (form, given) = words.split_first().filter(|(f, _)| *f != "-v" && *f != "--")?;
    let pieces = re!("(%%|%s|%b)").split(form);
    if pieces.iter().any(|p| !matches!(p.as_str(), "%%" | "%s" | "%b") && p.contains('%')) {
        return None;
    }
    let slots = pieces.iter().filter(|p| matches!(p.as_str(), "%s" | "%b")).count();
    let (mut args, mut text) = (given.iter().peekable(), String::new());
    loop {
        for p in &pieces {
            text += match p.as_str() {
                "%s" | "%b" => args.next().map_or("", |w| w.s.as_str()),
                "%%" => "%",
                p => p,
            };
        }
        if slots == 0 || args.peek().is_none() {
            break;
        }
    }
    Some(vec![re!(r"\\([ntr\\])").sub(&text, |m| match m.g(1) { "n" => "\n", "t" => "\t", "r" => "\r", _ => "\\" }.to_owned())])
}
