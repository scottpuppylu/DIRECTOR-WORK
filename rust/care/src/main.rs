//! dw-care: the words of this part, until main.rs of dw knows them.
fn main() {
    let mut all: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let name = if all.is_empty() { String::new() } else { all.remove(0) };
    let Some((text, code)) = dw_care::run(&name, &all) else {
        for (name, when, words) in dw_care::COMMANDS {
            eprintln!("dw {name} {}\n    {when}", words.join(" "));
        }
        std::process::exit(64);
    };
    if code == 0 { println!("{text}") } else { eprintln!("{text}") }
    std::process::exit(code);
}
