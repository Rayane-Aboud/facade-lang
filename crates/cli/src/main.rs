use std::env;
use std::fs;
use std::io::{self, IsTerminal};
use std::process::ExitCode;

const USAGE: &str = "usage: facadec check <file.fcd>

Checks dimensions, units and kinds of quantity, design rules (`where`,
`check`) and tolerance stack-ups. Construction plans (`plan`, `install`):
preview, only the order of installation is checked.";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let path = match args.as_slice() {
        [cmd, path] if cmd == "check" => path,
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    let source = match fs::read_to_string(path) {
        Ok(source) => source,
        Err(err) => {
            eprintln!("error: cannot read `{path}`: {err}");
            return ExitCode::from(2);
        }
    };

    let diagnostics = semantics::check(&source);
    // Colours only for a real terminal, not for pipes, files or tests.
    let color = io::stderr().is_terminal();
    for d in &diagnostics {
        eprint!("{}", diagnostics::render(d, path, &source, color));
    }
    // Warnings are printed, but only errors reject the program.
    if diagnostics.iter().any(|d| d.is_error()) {
        ExitCode::from(1)
    } else {
        println!("ok: {path}");
        ExitCode::SUCCESS
    }
}
