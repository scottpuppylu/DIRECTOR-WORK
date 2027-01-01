//! Regular expressions that answer as Python's do, with a limit on the steps, and the few text functions of Python the rules lean on.
//! One rule, one meaning: the same pattern text, the same answer on every machine, and a pattern that explodes stops at the same step.
#[allow(clippy::all, dead_code, unexpected_cfgs)]
pub mod compile;
#[allow(clippy::all, dead_code)]
pub mod engine;
pub mod py;
pub mod re;
pub use re::{Match, Re, budget};
