//! The words every part of `dw` speaks. Types only: no file, no clock, no judgement. A change here touches every part, so it is made by one hand.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

pub type Fields = BTreeMap<String, String>;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Cld,
    Cdx,
    Agy,
    Dsh,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// a shell line (`Action::line`)
    Shell,
    /// writes the files in `Action::files`
    Write,
    /// reads the files in `Action::files`
    Read,
    /// hands work to another agent (`Action::line` is its order)
    Dispatch,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Moment {
    SessionStart,
    UserSaid,
    Before,
    After,
    Stop,
    AgentEnd,
}

/// One thing that is about to happen or has happened, the same form on every platform.
#[derive(Clone, Debug)]
pub struct Action {
    pub platform: Platform,
    pub moment: Moment,
    pub session: String,
    /// the agent inside the conversation; empty: the main one
    pub agent: String,
    pub tool: String,
    pub kind: Kind,
    /// which shell reads `line`: "bash", "powershell", "cmd", or "" when it is not known
    pub shell: String,
    pub line: String,
    pub files: Vec<String>,
    pub cwd: PathBuf,
    /// the project's folder; None: this is no project, and nothing may be left here
    pub project: Option<PathBuf>,
    /// what the platform sent, for the part that needs more
    pub raw: Value,
}

// ---------------------------------------------------------------- what happened (block 1)

/// One line of a conversation's record. It is only ever added to. No secret, no words of the user: a pointer to where they are.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Fact {
    /// the form of this line; a reader that meets a higher number keeps the line and says so
    pub v: u32,
    /// unique, and in the order they were written: milliseconds - program - count
    pub id: String,
    pub at_ms: u64,
    pub session: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub agent: String,
    /// "consent.given", "job.ended", "said" ... : the list is `facts/KINDS.md`
    pub kind: String,
    /// the one thing it is about: an order, a file, a rule, a message of the user
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub data: Value,
}

/// Three things that were one in 6.x: nothing there, cannot be read, and read with some lines broken.
#[derive(Debug)]
pub enum Got<T> {
    All(T),
    Nothing,
    /// what could be read, and which lines could not
    Partly(T, Vec<String>),
    Unreadable(String),
}

pub trait Facts {
    /// Returns only when the line is safely written. An error is never silent: the caller says it.
    fn add(&self, session: &str, agent: &str, kind: &str, about: &str, data: Value) -> Result<String, String>;
    /// What `session` holds after the line `after` ("" : from the start).
    fn since(&self, session: &str, after: &str) -> Got<Vec<Fact>>;
    /// The latest line of `kind` about `about`, over all conversations of the project.
    fn latest(&self, kind: &str, about: &str) -> Got<Option<Fact>>;
    /// Every line of `kind`, over all conversations of the project, oldest first.
    fn every(&self, kind: &str) -> Got<Vec<Fact>>;
}

// ---------------------------------------------------------------- what was found (blocks 5 and 6)

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weight {
    Note,
    Warn,
    /// stop until the user has said yes
    Ask,
    /// stop
    Deny,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Finding {
    /// "G10"
    pub rule: String,
    pub weight: Weight,
    /// what happened, by name ("delete.not_recoverable"): tests look at this, never at the sentence
    pub code: String,
    pub fields: Fields,
}

/// The answer of one check. "Not checked" is its own answer and can never pass for "nothing found".
#[derive(Clone, PartialEq, Debug)]
pub enum Verdict {
    Clear,
    /// all of them, not only the first
    Found(Vec<Finding>),
    /// why, and whether what was not looked at is one of the most dangerous kinds (then it stops)
    NotChecked { why: String, dangerous: bool },
}

pub trait Check {
    fn name(&self) -> &'static str;
    fn look(&self, action: &Action, facts: &dyn Facts) -> Verdict;
}

// ---------------------------------------------------------------- what is to be said (block 2)

/// One thing to say. Said again only when `state` changes; gone when it is settled. The sentence is made in one place from `code` and `fields`.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Notice {
    pub code: String,
    /// which thing
    pub about: String,
    /// how it stands now; the same state is never said twice in a conversation
    pub state: String,
    pub weight: Weight,
    pub fields: Fields,
}

/// A part that knows something worth saying at a moment. It lists all that is open now; the one way out chooses.
pub trait Source {
    fn name(&self) -> &'static str;
    fn open(&self, action: &Action, facts: &dyn Facts) -> Vec<Notice>;
}
