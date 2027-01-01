//! CPython's regex compiler in Rust. `compile` gives the words `_sre.compile` would get; an engine for them is rustpython-sre_engine.
pub mod pystr;
#[allow(clippy::all)]
mod sre_compile;
pub use sre_compile::Program;
pub(crate) use sre_compile::tables;
pub use sre_compile::tables::{PYTHON, SRE_MAGIC, UNICODE};
use pystr::{PythonCodePoint, PythonString};

pub const I: u32 = 2;
pub const M: u32 = 8;
pub const S: u32 = 16;
pub const X: u32 = 64;
pub const A: u32 = 256;

/// Python frames a compile may use: what is left of 1,000 when `re.compile` is called near the top of a script.
pub const BUDGET: usize = 990;

/// `re.compile(pattern, flags)` for a str pattern. The error is the text Python gives, position included.
pub fn compile(pattern: &str, flags: u32) -> Result<Program, String> {
    compile_raw(&PythonString::from(pattern), flags, true, BUDGET)
}

/// As `compile`, for text that may hold lone surrogates, and for bytes patterns (`text` false: one code point per byte).
pub fn compile_raw(pattern: &PythonString, flags: u32, text: bool, budget: usize) -> Result<Program, String> {
    sre_compile::compile(pattern, flags, text, budget).map_err(|e| e.code_points().map(|c| c.as_char().unwrap_or('\u{fffd}')).collect())
}

pub fn from_codes(codes: impl Iterator<Item = u32>) -> PythonString {
    let mut s = PythonString::new();
    s.extend(codes.filter_map(PythonCodePoint::new));
    s
}
