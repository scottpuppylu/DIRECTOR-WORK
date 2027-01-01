//! Stands for the Python of a check in tests/shell.rs: fake_check DO [FILE...]. It says what stands in the files, so a mixed version is seen.
use std::io::{Read, Write};

fn main() {
    let mut args = std::env::args().skip(1);
    let what = args.next().unwrap_or_default();
    let mut raw = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut raw);
    let said: Vec<String> = args.map(|p| std::fs::read_to_string(p).unwrap_or_else(|_| "GONE".into()).trim().to_string()).collect();
    let code = match what.as_str() {
        "say" => {
            println!("{}", said.join("|"));
            0
        }
        "echo" => {
            let _ = std::io::stdout().write_all(&raw);
            0
        }
        "stop" => {
            let _ = std::io::stderr().write_all(b"BLOCKED \xff\xe4\xb8\xad");
            2
        }
        "quiet" => 0,
        "hang" => {
            std::thread::sleep(std::time::Duration::from_secs(20));
            0
        }
        _ => 1,
    };
    std::process::exit(code);
}
