//! The text functions of Python whose small print matters: what counts as white space and as the end of a line.

pub fn is_space(c: char) -> bool {
    crate::engine::unicode::is_space(u32::from(c))
}

pub fn strip(text: &str) -> &str {
    text.trim_matches(is_space)
}

pub fn lstrip(text: &str) -> &str {
    text.trim_start_matches(is_space)
}

pub fn rstrip(text: &str) -> &str {
    text.trim_end_matches(is_space)
}

/// `text.split()`
pub fn split(text: &str) -> Vec<&str> {
    text.split(is_space).filter(|w| !w.is_empty()).collect()
}

/// `" ".join(text.split())`
pub fn one_line(text: &str) -> String {
    split(text).join(" ")
}

/// `text.splitlines()`
pub fn lines(text: &str) -> Vec<&str> {
    let (mut out, mut from) = (vec![], 0);
    let mut it = text.char_indices().peekable();
    while let Some((at, c)) = it.next() {
        if !matches!(c, '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}') {
            continue;
        }
        out.push(text.get(from..at).unwrap_or(""));
        from = at + c.len_utf8();
        if c == '\r' && it.peek().is_some_and(|(_, n)| *n == '\n') {
            it.next();
            from += 1;
        }
    }
    if from < text.len() {
        out.push(text.get(from..).unwrap_or(""));
    }
    out
}

/// The place of `what` at or after `from`.
pub fn find(text: &str, what: &str, from: usize) -> Option<usize> {
    text.get(from..).and_then(|t| t.find(what)).map(|at| at + from)
}

/// The character at a byte offset.
pub fn at(text: &str, i: usize) -> Option<char> {
    text.get(i..).and_then(|t| t.chars().next())
}

/// Does `what` stand at this place?
pub fn on(text: &str, i: usize, what: &str) -> bool {
    text.get(i..).is_some_and(|t| t.starts_with(what))
}

/// `text[a:b]` by bytes; what is not there is "".
pub fn cut(text: &str, from: usize, to: usize) -> &str {
    let down = |mut k: usize| {
        k = k.min(text.len());
        while !text.is_char_boundary(k) {
            k -= 1;
        }
        k
    };
    text.get(down(from)..down(to)).unwrap_or("")
}

/// `text[:n]` counted in characters.
pub fn head(text: &str, n: usize) -> String {
    text.chars().take(n).collect()
}

/// `c.isprintable()`
pub fn is_printable(c: char) -> bool {
    let (table, c) = (crate::compile::tables::PRINTABLE, u32::from(c));
    let i = table.partition_point(|&(_, last)| last < c);
    table.get(i).is_some_and(|&(first, _)| first <= c)
}

/// `c.isalnum()`
pub fn is_alnum(c: char) -> bool {
    crate::engine::unicode::is_alnum(u32::from(c))
}
