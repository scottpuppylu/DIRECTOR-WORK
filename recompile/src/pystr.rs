//! A Python `str` that may hold lone surrogates. Cut down from python_string.rs and python_code_point.rs of
//! TrogonStack/trogonai (commit 9cedb076ca, Apache-2.0).

/// A code point up to U+10FFFF, which may be a surrogate. Code points order by their numbers, as Python compares
/// the characters of two strings.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PythonCodePoint {
    value: u32,
}

impl PythonCodePoint {
    /// The code point as a number, which Python's `ord` returns.
    pub fn as_u32(self) -> u32 {
        self.value
    }

    /// The code point as a `char`, or `None` for a surrogate.
    pub fn as_char(self) -> Option<char> {
        char::from_u32(self.value)
    }

    /// `None` past U+10FFFF.
    pub fn new(value: u32) -> Option<Self> {
        (value <= 0x10_FFFF).then_some(Self { value })
    }
}

impl From<char> for PythonCodePoint {
    fn from(c: char) -> Self {
        Self { value: u32::from(c) }
    }
}

/// The code points of a Python `str`, in order. Strings order by their code points, as Python compares them: the
/// encoding below keeps that order byte for byte.
#[derive(Clone, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct PythonString {
    /// UTF-8, except that a surrogate is encoded on its own in three bytes, as UTF-8 encodes the code points
    /// around it.
    bytes: Vec<u8>,
}

impl PythonString {
    /// The empty string.
    pub const fn new() -> Self {
        Self { bytes: Vec::new() }
    }

    /// Appends `code_point`, which may be a surrogate.
    pub fn push(&mut self, code_point: PythonCodePoint) {
        match code_point.as_char() {
            Some(c) => self.bytes.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
            None => {
                let value = code_point.as_u32();
                self.bytes.extend([
                    0xE0 | (value >> 12) as u8,
                    0x80 | ((value >> 6) & 0x3F) as u8,
                    0x80 | (value & 0x3F) as u8,
                ]);
            }
        }
    }

    /// Appends `text`.
    pub fn push_str(&mut self, text: &str) {
        self.bytes.extend_from_slice(text.as_bytes());
    }

    /// The code points, in order.
    pub fn code_points(&self) -> CodePoints<'_> {
        CodePoints { bytes: &self.bytes }
    }

    /// The string as a `&str`, or `None` when it holds a surrogate.
    pub fn as_str(&self) -> Option<&str> {
        std::str::from_utf8(&self.bytes).ok()
    }

    /// Whether the string holds no code point.
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// `len(text)`: the number of code points.
    pub fn len(&self) -> usize {
        self.code_points().count()
    }
}

/// The code points of a [`PythonString`], from [`PythonString::code_points`].
#[derive(Clone, Debug)]
pub struct CodePoints<'s> {
    bytes: &'s [u8],
}

impl Iterator for CodePoints<'_> {
    type Item = PythonCodePoint;

    fn next(&mut self) -> Option<PythonCodePoint> {
        let lead = *self.bytes.first()?;
        let (width, bits) = match lead {
            0x00..=0x7F => (1, lead),
            0xC0..=0xDF => (2, lead & 0x1F),
            0xE0..=0xEF => (3, lead & 0x0F),
            _ => (4, lead & 0x07),
        };
        let (encoded, rest) = self.bytes.split_at_checked(width)?;
        self.bytes = rest;
        let value = encoded[1..]
            .iter()
            .fold(u32::from(bits), |value, byte| (value << 6) | u32::from(byte & 0x3F));
        PythonCodePoint::new(value)
    }
}

impl Extend<PythonCodePoint> for PythonString {
    fn extend<I: IntoIterator<Item = PythonCodePoint>>(&mut self, code_points: I) {
        for code_point in code_points {
            self.push(code_point);
        }
    }
}

impl From<&str> for PythonString {
    fn from(text: &str) -> Self {
        Self {
            bytes: text.as_bytes().to_vec(),
        }
    }
}

impl From<String> for PythonString {
    fn from(text: String) -> Self {
        Self {
            bytes: text.into_bytes(),
        }
    }
}
