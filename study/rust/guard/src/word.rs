//! A word of a line, and a command with what is known about where its words come from.
use rules::py;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shell {
    Bash,
    Ps,
    Cmd,
}

impl Shell {
    /// The characters that quote, and the one that escapes.
    pub fn marks(self) -> (&'static str, char) {
        match self {
            Shell::Bash => ("'\"", '\\'),
            Shell::Ps => ("'\"", '`'),
            Shell::Cmd => ("\"", '^'),
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Word {
    pub s: String,
    /// every text the word may become, when that is not the word itself
    pub alts: Vec<String>,
    pub quoted: bool,
    pub dynamic: bool,
    /// its text is known only when it runs
    pub unknown: bool,
    /// its `$` stand in quotes that keep them
    pub plain: bool,
    /// the word without the back strokes bash takes away
    pub bare: Option<String>,
}

impl Word {
    pub fn texts(&self) -> Vec<Word> {
        if self.alts.is_empty() { vec![self.clone()] } else { self.alts.iter().map(|a| a.as_str().into()).collect() }
    }
    /// The word, then its other texts.
    pub fn and_texts(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.s.as_str()).chain(self.alts.iter().map(String::as_str))
    }
    pub fn is_flag(&self) -> bool {
        self.s.starts_with('-') && self.s.len() > 1
    }
}

impl From<&str> for Word {
    fn from(s: &str) -> Word {
        Word { s: s.to_owned(), ..Word::default() }
    }
}
impl From<String> for Word {
    fn from(s: String) -> Word {
        Word { s, ..Word::default() }
    }
}
impl std::ops::Deref for Word {
    type Target = str;
    fn deref(&self) -> &str {
        &self.s
    }
}
impl AsRef<str> for Word {
    fn as_ref(&self) -> &str {
        &self.s
    }
}
impl PartialEq<str> for Word {
    fn eq(&self, o: &str) -> bool {
        self.s == o
    }
}
impl PartialEq<&str> for Word {
    fn eq(&self, o: &&str) -> bool {
        self.s == *o
    }
}

/// name -> what it may hold; None: known only when it runs. "alias x" and "held x" stand beside the names.
pub type Values = BTreeMap<String, Option<Vec<String>>>;
pub type Shared = Rc<RefCell<Values>>;

/// The words of one command; `depth` counts the `$( )` around it.
#[derive(Clone, Default, Debug)]
pub struct Words {
    pub w: Vec<Word>,
    pub depth: usize,
}

#[derive(Clone, Default, Debug)]
pub struct Args {
    pub w: Vec<Word>,
    /// what the command gets through the pipe or from `find`, as names
    pub piped: Vec<Word>,
    pub ps: bool,
    pub cmd: bool,
    /// the "command" is a quoted text that is only shown
    pub text: bool,
    pub first: String,
    /// the commands before it in the pipe
    pub fed: Vec<Cmd>,
    /// NAME=value before the command
    pub lead: Vec<String>,
    pub values: Option<Shared>,
}

#[derive(Clone, Debug)]
pub struct Cmd {
    pub name: String,
    pub rest: Rc<Args>,
}

impl std::ops::Deref for Args {
    type Target = Vec<Word>;
    fn deref(&self) -> &Vec<Word> {
        &self.w
    }
}

impl<W: Into<Word>> FromIterator<W> for Args {
    fn from_iter<T: IntoIterator<Item = W>>(it: T) -> Args {
        Args { w: it.into_iter().map(Into::into).collect(), ..Args::default() }
    }
}

impl From<Vec<Word>> for Args {
    fn from(w: Vec<Word>) -> Args {
        Args { w, ..Args::default() }
    }
}

impl From<&[Word]> for Args {
    fn from(w: &[Word]) -> Args {
        w.to_vec().into()
    }
}

pub fn has(words: &[Word], one: &str) -> bool {
    words.iter().any(|w| w.s == one)
}

pub fn has_any(words: &[Word], some: &[&str]) -> bool {
    words.iter().any(|w| some.contains(&w.s.as_str()))
}

pub fn first(words: &[Word]) -> &str {
    words.first().map_or("", |w| w.s.as_str())
}

/// Word `i`, or "".
pub fn nth(words: &[Word], i: usize) -> &str {
    words.get(i).map_or("", |w| w.s.as_str())
}

/// The words from `i` on.
pub fn from(words: &[Word], i: usize) -> &[Word] {
    words.get(i..).unwrap_or(&[])
}

pub fn join(words: &[Word]) -> String {
    words.iter().map(|w| w.s.as_str()).collect::<Vec<_>>().join(" ")
}

/// The name a command is known by: the last part of its path, small letters, no `.exe`.
pub fn command_name(word: &str) -> String {
    let low = word.rsplit(['/', '\\']).next().unwrap_or("").to_lowercase();
    // `$` also stands before a last line end
    match low.strip_suffix(".exe") {
        Some(n) => n.to_owned(),
        None => low.strip_suffix(".exe\n").map_or(low.clone(), |n| format!("{n}\n")),
    }
}

pub fn words_of(text: &str) -> Vec<Word> {
    py::split(text).into_iter().map(Word::from).collect()
}
