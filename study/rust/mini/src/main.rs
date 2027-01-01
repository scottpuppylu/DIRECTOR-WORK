use std::io::Read as _;
fn main() {
    let record = std::env::args().nth(1).unwrap_or_default();
    let mut raw = vec![];
    let _ = std::io::stdin().lock().read_to_end(&mut raw);
    let (code, words) = mini::judge(&mini::ready(), &String::from_utf8_lossy(&raw), &record);
    eprint!("{words}");
    std::process::exit(code);
}
