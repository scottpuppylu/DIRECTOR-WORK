//! dw: one program for the four platforms. See rust/README.md.
mod doctor;
mod facts;
mod guard;
mod hook;
mod platform;
mod rules;
mod say;
mod store;
mod wire;

use std::path::PathBuf;

const HELP: &str = "dw hook --platform cld|cdx|agy|dsh --kind gate|other --check NAME [-- MORE]   what the platforms call
dw version [--project DIR]                  this program, and what the project uses
dw doctor --project DIR [--repair]          is everything there; --repair puts back what is missing
dw switch --project DIR [--pack DIR]        put a version in and use it (no --pack: the DW installed in the project)
dw rollback --project DIR [--off]           the version before; --off: the hooks as they were before dw
  --director DIR   where the DIRECTOR folder is, when it is not DIR/DIRECTOR
  exit codes: hook as the platform reads them (70: no answer); the others 0 done, 1 not done, 64 wrong words";

/// The words of a command line: `--name value`, `--flag`, and what stands behind `--`.
pub struct Args {
    words: Vec<String>,
    pub more: Vec<String>,
}

impl Args {
    fn new(all: Vec<String>) -> Args {
        let mut words = all;
        let more = match words.iter().position(|w| w == "--") {
            Some(at) => words.split_off(at).into_iter().skip(1).collect(),
            None => Vec::new(),
        };
        Args { words, more }
    }
    pub fn get(&self, name: &str) -> Option<&str> {
        let at = self.words.iter().position(|w| w == name)?;
        self.words.get(at + 1).map(String::as_str)
    }
    pub fn has(&self, name: &str) -> bool {
        self.words.iter().any(|w| w == name)
    }
    /// The project and its DIRECTOR/dw folder.
    fn places(&self) -> Result<(PathBuf, PathBuf), String> {
        let project = self.get("--project").ok_or("--project DIR is missing")?;
        let project = std::path::absolute(project).map_err(|e| format!("{project}: {e}"))?;
        let director = match self.get("--director") {
            Some(d) => std::path::absolute(d).map_err(|e| format!("{d}: {e}"))?,
            None => project.join("DIRECTOR"),
        };
        if !director.is_dir() {
            return Err(format!("{} 不是資料夾：這個專案沒有裝 DW，或用 --director 指給我", director.display()));
        }
        Ok((project, director.join("dw")))
    }
}

fn run(name: &str, args: &Args) -> Result<(String, i32), String> {
    match name {
        "version" => {
            let mut text = format!("dw {}", env!("CARGO_PKG_VERSION"));
            if args.has("--project") {
                text += &format!("\n{}", store::describe(&args.places()?.1));
            }
            Ok((text, 0))
        }
        "doctor" => {
            let (project, dw) = args.places()?;
            Ok(doctor::look(&project, &dw, args.has("--repair")))
        }
        "switch" => {
            let (project, dw) = args.places()?;
            store::switch(&project, &dw, args.get("--pack").map(PathBuf::from)).map(|t| (t, 0))
        }
        "rollback" => {
            let (project, dw) = args.places()?;
            let done = if args.has("--off") { wire::off(&project, &dw) } else { store::rollback(&dw) };
            done.map(|t| (t, 0))
        }
        _ => Err(String::new()),
    }
}

fn main() {
    let mut all = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned());
    let name = all.next().unwrap_or_default();
    let args = Args::new(all.collect());
    let code = if name == "hook" {
        hook::main(&args)
    } else {
        match run(&name, &args) {
            Ok((text, code)) => {
                println!("{text}");
                code
            }
            Err(why) if why.is_empty() => {
                eprintln!("{HELP}");
                64
            }
            Err(why) => {
                eprintln!("DW: {why}");
                1
            }
        }
    };
    std::process::exit(code);
}
