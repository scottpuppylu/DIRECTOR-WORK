//! Study E26: one name for the file system. Native: std. WASM: asks the JavaScript around it (two imports: `ask`, `take`).
#[cfg(not(target_arch = "wasm32"))]
mod it {
    pub use std::fs;
    pub use std::path::{Path, PathBuf};
    pub const WINDOWS: bool = cfg!(windows);
    pub fn absolute(p: &str) -> Option<PathBuf> { std::path::absolute(p).ok() }
    pub fn cwd() -> Option<String> { std::env::current_dir().ok().map(|p| p.to_string_lossy().into_owned()) }
    pub fn temp_dir() -> PathBuf { std::env::temp_dir() }
    pub fn is_dir(p: &str) -> bool { Path::new(p).is_dir() }
    pub fn is_file(p: &str) -> bool { Path::new(p).is_file() }
    pub fn env(n: &str) -> Option<String> { std::env::var_os(n).map(|v| v.to_string_lossy().into_owned()) }
}

#[cfg(target_arch = "wasm32")]
mod it {
    use std::borrow::Cow;
    use std::io::{Error, ErrorKind, Result};
    pub use typed_path::{Utf8WindowsPath as Path, Utf8WindowsPathBuf as PathBuf};
    pub const WINDOWS: bool = true;

    #[link(wasm_import_module = "dw")]
    unsafe extern "C" {
        fn ask(op: i32, a: *const u8, an: usize, b: *const u8, bn: usize) -> i32;
        fn take(to: *mut u8);
    }
    /// The answer of the host; an error is a negative number: -2 not there, -17 is there already, else other.
    pub fn host(op: i32, a: &str, b: &[u8]) -> Result<Vec<u8>> {
        // SAFETY: both ranges are valid for the call; `take` fills exactly the length `ask` named
        let n = unsafe { ask(op, a.as_ptr(), a.len(), b.as_ptr(), b.len()) };
        match n {
            0.. => {
                let mut out = vec![0u8; n as usize];
                unsafe { take(out.as_mut_ptr()) };
                Ok(out)
            }
            -2 => Err(ErrorKind::NotFound.into()),
            -17 => Err(ErrorKind::AlreadyExists.into()),
            _ => Err(Error::other("host")),
        }
    }
    fn text(op: i32, a: &str, b: &[u8]) -> Result<String> { host(op, a, b).map(|v| String::from_utf8_lossy(&v).into_owned()) }
    pub fn absolute(p: &str) -> Option<PathBuf> { text(17, p, b"").ok().map(PathBuf::from) }
    pub fn cwd() -> Option<String> { text(17, ".", b"").ok() }
    pub fn temp_dir() -> PathBuf { PathBuf::from(text(16, "", b"").unwrap_or_default()) }
    pub fn env(n: &str) -> Option<String> { text(15, n, b"").ok() }
    fn kind(p: &str) -> Option<char> { text(18, p, b"").ok()?.chars().next() }
    pub fn is_dir(p: &str) -> bool { kind(p) == Some('d') }
    pub fn is_file(p: &str) -> bool { kind(p) == Some('f') }

    pub trait Lossy { fn to_string_lossy(&self) -> Cow<'_, str>; }
    impl Lossy for Path { fn to_string_lossy(&self) -> Cow<'_, str> { Cow::Borrowed(self.as_str()) } }
    impl Lossy for String { fn to_string_lossy(&self) -> Cow<'_, str> { Cow::Borrowed(self) } }
    pub trait Seen { fn is_dir(&self) -> bool; fn is_file(&self) -> bool; fn exists(&self) -> bool; }
    impl Seen for Path {
        fn is_dir(&self) -> bool { is_dir(self.as_str()) }
        fn is_file(&self) -> bool { is_file(self.as_str()) }
        fn exists(&self) -> bool { kind(self.as_str()).is_some() }
    }

    pub mod fs {
        use super::{Path, PathBuf, Result, host, text};
        #[derive(Clone, Copy)]
        pub struct FileType(char);
        impl FileType {
            pub fn is_dir(&self) -> bool { self.0 == 'd' }
            pub fn is_file(&self) -> bool { self.0 == 'f' }
            pub fn is_symlink(&self) -> bool { self.0 == 'l' }
        }
        pub struct Metadata(char, u64);
        impl Metadata {
            pub fn is_dir(&self) -> bool { self.0 == 'd' }
            pub fn is_file(&self) -> bool { self.0 == 'f' }
            pub fn len(&self) -> u64 { self.1 }
            pub fn file_type(&self) -> FileType { FileType(self.0) }
        }
        pub struct DirEntry { up: PathBuf, name: String, kind: char }
        impl DirEntry {
            pub fn file_name(&self) -> String { self.name.clone() }
            pub fn path(&self) -> PathBuf { self.up.join(&self.name) }
            pub fn file_type(&self) -> Result<FileType> { Ok(FileType(self.kind)) }
            pub fn metadata(&self) -> Result<Metadata> { symlink_metadata(self.path()) }
        }
        pub fn symlink_metadata(p: impl AsRef<str>) -> Result<Metadata> {
            let t = text(1, p.as_ref(), b"")?;
            Ok(Metadata(t.chars().next().unwrap_or('o'), t.get(1..).and_then(|n| n.parse().ok()).unwrap_or(0)))
        }
        pub fn canonicalize(p: impl AsRef<str>) -> Result<PathBuf> { text(2, p.as_ref(), b"").map(PathBuf::from) }
        pub fn read_link(p: impl AsRef<str>) -> Result<PathBuf> { text(3, p.as_ref(), b"").map(PathBuf::from) }
        pub fn read_dir(p: impl AsRef<str>) -> Result<std::vec::IntoIter<Result<DirEntry>>> {
            let (up, t) = (PathBuf::from(p.as_ref()), text(4, p.as_ref(), b"")?);
            Ok(t.split('\0').filter(|r| !r.is_empty()).map(|r| Ok(DirEntry { up: up.clone(), kind: r.chars().next().unwrap_or('o'), name: r.get(1..).unwrap_or("").to_owned() })).collect::<Vec<_>>().into_iter())
        }
        pub fn read(p: impl AsRef<str>) -> Result<Vec<u8>> { host(5, p.as_ref(), b"") }
        pub fn read_to_string(p: impl AsRef<str>) -> Result<String> { text(5, p.as_ref(), b"") }
        pub fn append(p: impl AsRef<str>, b: &[u8]) -> Result<()> { host(6, p.as_ref(), b).map(|_| ()) }
        pub fn write(p: impl AsRef<str>, b: impl AsRef<[u8]>) -> Result<()> { host(7, p.as_ref(), b.as_ref()).map(|_| ()) }
        pub fn create_dir(p: impl AsRef<str>) -> Result<()> { host(8, p.as_ref(), b"").map(|_| ()) }
        pub fn create_dir_all(p: impl AsRef<str>) -> Result<()> { host(9, p.as_ref(), b"").map(|_| ()) }
        pub fn remove_dir_all(p: impl AsRef<str>) -> Result<()> { host(10, p.as_ref(), b"").map(|_| ()) }
        pub fn hard_link(a: impl AsRef<str>, b: impl AsRef<str>) -> Result<()> { host(11, a.as_ref(), b.as_ref().as_bytes()).map(|_| ()) }
        pub fn copy(a: impl AsRef<str>, b: impl AsRef<str>) -> Result<u64> { host(12, a.as_ref(), b.as_ref().as_bytes()).map(|_| 0) }
        pub fn rename(a: impl AsRef<str>, b: impl AsRef<str>) -> Result<()> { host(13, a.as_ref(), b.as_ref().as_bytes()).map(|_| ()) }
        pub fn is_reparse(p: &str) -> bool { symlink_metadata(Path::new(p)).is_ok_and(|m| m.0 == 'l') }
    }
    pub fn git(folder: &str, args: &[&str]) -> Result<String> { text(14, folder, args.join("\0").as_bytes()) }
}
pub use it::*;
