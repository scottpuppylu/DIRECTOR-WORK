//! One pattern on one text. Places are byte offsets into the text, as everywhere else in Rust; the engine counts characters, `Places` turns them round.
use crate::compile::{self, Program};
use crate::engine::{Request, State, engine::Fuel};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

pub use crate::compile::{A, I, M, S, X};

/// How much one action may cost, counted in steps and not in time: every machine stops at the same step, so every machine gives the same answer.
pub mod budget {
    use std::cell::{Cell, RefCell};

    /// One pattern on one text: this many, and some for every character, but never over `MOST`.
    pub const ONE: u64 = 1_000_000;
    pub const PER_CHARACTER: u64 = 200;
    pub const MOST: u64 = 5_000_000;
    /// A whole action.
    pub const ACTION: u64 = 50_000_000;

    thread_local! {
        static LEFT: Cell<u64> = const { Cell::new(ACTION) };
        static STOPPED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    /// A new action begins.
    pub fn start(steps: u64) {
        LEFT.set(steps);
        STOPPED.with_borrow_mut(Vec::clear);
    }

    pub fn left() -> u64 {
        LEFT.get()
    }

    pub(super) fn allowed(characters: usize) -> u64 {
        (ONE + PER_CHARACTER * characters as u64).min(MOST).min(LEFT.get())
    }

    pub(super) fn used(steps: u64) {
        LEFT.set(LEFT.get().saturating_sub(steps));
    }

    pub(super) fn stop(pattern: &str) {
        STOPPED.with_borrow_mut(|s| s.push(pattern.chars().take(80).collect()));
    }

    /// Has nothing been stopped since the action began?
    pub fn quiet() -> bool {
        STOPPED.with_borrow(Vec::is_empty)
    }

    /// The patterns that reached the limit since the last call. Not empty: what was asked since then was NOT checked, whatever it answered.
    pub fn stopped() -> Vec<String> {
        STOPPED.take()
    }
}

pub struct Re {
    pattern: String,
    program: Program,
}

#[derive(Clone, Debug)]
pub struct Match<'t> {
    text: &'t str,
    spans: Vec<Option<(usize, usize)>>,
}

impl<'t> Match<'t> {
    pub fn start(&self) -> usize {
        self.span(0).map_or(0, |s| s.0)
    }
    pub fn end(&self) -> usize {
        self.span(0).map_or(0, |s| s.1)
    }
    pub fn span(&self, group: usize) -> Option<(usize, usize)> {
        self.spans.get(group).copied().flatten()
    }
    pub fn whole(&self) -> &'t str {
        self.g(0)
    }
    /// The text of a group; "" when the group took no part.
    pub fn g(&self, group: usize) -> &'t str {
        self.get(group).unwrap_or("")
    }
    pub fn get(&self, group: usize) -> Option<&'t str> {
        self.span(group).and_then(|(a, b)| self.text.get(a..b))
    }
    /// The first group that took part, from group 1 on.
    pub fn first_group(&self) -> Option<&'t str> {
        (1..self.spans.len()).find_map(|k| self.get(k))
    }
}

/// From characters to bytes and back. Plain ASCII needs neither.
struct Places(Option<Vec<usize>>);

impl Places {
    fn of(text: &str) -> Places {
        Places((!text.is_ascii()).then(|| text.char_indices().map(|(at, _)| at).chain([text.len()]).collect()))
    }
    fn byte(&self, character: usize) -> usize {
        self.0.as_ref().map_or(character, |p| p.get(character).or(p.last()).copied().unwrap_or(0))
    }
    fn character(&self, byte: usize) -> usize {
        self.0.as_ref().map_or(byte, |p| p.partition_point(|at| *at < byte))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum How {
    Search,
    Match,
    Full,
}

impl Re {
    /// The error is the text Python gives.
    pub fn new(pattern: &str, flags: u32) -> Result<Re, String> {
        let made = std::panic::catch_unwind(|| compile::compile(pattern, flags)).unwrap_or_else(|_| Err("the pattern could not be read".into()));
        Ok(Re { pattern: pattern.to_owned(), program: made? })
    }

    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    fn run<'t>(&self, text: &'t str, places: &Places, from: usize, how: How, must_advance: bool) -> Option<Match<'t>> {
        let mut asked = Request::new(text, from, usize::MAX, &self.program.code, how == How::Full);
        asked.must_advance = must_advance;
        let allowed = budget::allowed(asked.end);
        let mut state = State::default();
        state.fuel = Fuel(allowed);
        let hit = if how == How::Search { state.search(asked) } else { state.reset(&asked, asked.start); state.py_match(&asked) };
        budget::used(allowed - state.fuel.0);
        if state.stopped {
            budget::stop(&self.pattern);
            return None;
        }
        if !hit {
            return None;
        }
        let mut spans = vec![Some((places.byte(state.start), places.byte(state.cursor.position)))];
        for k in 0..self.program.groups {
            let (a, b) = state.marks.get(k);
            spans.push((a.is_some() && b.is_some()).then(|| (places.byte(a.unpack()), places.byte(b.unpack()))));
        }
        Some(Match { text, spans })
    }

    pub fn search<'t>(&self, text: &'t str) -> Option<Match<'t>> {
        self.run(text, &Places::of(text), 0, How::Search, false)
    }
    pub fn search_from<'t>(&self, text: &'t str, from: usize) -> Option<Match<'t>> {
        let places = Places::of(text);
        self.run(text, &places, places.character(from), How::Search, false)
    }
    /// At the start of the text.
    pub fn starts<'t>(&self, text: &'t str) -> Option<Match<'t>> {
        self.run(text, &Places::of(text), 0, How::Match, false)
    }
    /// At exactly this place; what stands before it is still seen by a look back.
    pub fn at<'t>(&self, text: &'t str, from: usize) -> Option<Match<'t>> {
        let places = Places::of(text);
        self.run(text, &places, places.character(from), How::Match, false)
    }
    pub fn full<'t>(&self, text: &'t str) -> Option<Match<'t>> {
        self.run(text, &Places::of(text), 0, How::Full, false)
    }
    pub fn is(&self, text: &str) -> bool {
        self.full(text).is_some()
    }
    pub fn has(&self, text: &str) -> bool {
        self.search(text).is_some()
    }

    pub fn all<'t>(&self, text: &'t str) -> Vec<Match<'t>> {
        let (places, mut out, mut from, mut must) = (Places::of(text), vec![], 0, false);
        while let Some(m) = self.run(text, &places, from, How::Search, must) {
            must = m.start() == m.end();
            from = places.character(m.end());
            out.push(m);
        }
        out
    }

    pub fn sub(&self, text: &str, mut put: impl FnMut(&Match) -> String) -> String {
        let (mut out, mut at) = (String::new(), 0);
        for m in self.all(text) {
            out.push_str(text.get(at..m.start()).unwrap_or(""));
            out.push_str(&put(&m));
            at = m.end();
        }
        out.push_str(text.get(at..).unwrap_or(""));
        out
    }

    /// As `re.split`: the groups of the pattern stand between the pieces.
    pub fn split(&self, text: &str) -> Vec<String> {
        let (mut out, mut at) = (vec![], 0);
        for m in self.all(text) {
            out.push(text.get(at..m.start()).unwrap_or("").to_owned());
            out.extend((1..m.spans.len()).map(|k| m.g(k).to_owned()));
            at = m.end();
        }
        out.push(text.get(at..).unwrap_or("").to_owned());
        out
    }
}

type Made = HashMap<(String, u32), Arc<Re>>;
static MADE: LazyLock<Mutex<Made>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// A pattern put together while running, or read from a rules file: made once.
pub fn made(pattern: &str, flags: u32) -> Result<Arc<Re>, String> {
    let key = (pattern.to_owned(), flags);
    let mut kept = MADE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(found) = kept.get(&key) {
        return Ok(found.clone());
    }
    let new = Arc::new(Re::new(pattern, flags)?);
    kept.insert(key, new.clone());
    Ok(new)
}

/// `re.escape`
pub fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if "()[]{}?*+-|^$\\.&~# \t\n\r\u{b}\u{c}".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A pattern written in the program. It is made at its first use (some microseconds) and then kept.
#[macro_export]
macro_rules! re {
    ($pattern:expr) => {
        $crate::re!($pattern, 0)
    };
    ($pattern:expr, $flags:expr) => {{
        static KEPT: std::sync::LazyLock<$crate::Re> = std::sync::LazyLock::new(|| match $crate::Re::new($pattern, $flags) {
            Ok(made) => made,
            Err(why) => std::panic::panic_any(format!("a pattern of the program itself: {why}")),
        });
        &*KEPT
    }};
}
