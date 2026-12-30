use std::{
    env,
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

use psilopogon::event_log::{convert, load, statistics};

const USAGE: &str = "Usage: psilopogon info INPUT | psilopogon convert INPUT OUTPUT";

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let Err(error) = run(&args) {
        eprintln!("Error: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn run(args: &[std::ffi::OsString]) -> Result<(), Box<dyn std::error::Error>> {
    match args {
        [cmd, input] if cmd == "info" => {
            let stats = statistics(&load(Path::new(input))?.log)?;
            let mut stdout = io::stdout().lock();
            writeln!(stdout, "Traces: {}", stats.traces)?;
            writeln!(stdout, "Events: {}", stats.events)?;
            writeln!(stdout, "Unique activities: {}", stats.unique_activities)?;
            writeln!(stdout, "Unique variants: {}", stats.unique_variants)?;
        }
        [cmd, input, output] if cmd == "convert" => convert(Path::new(input), Path::new(output))?,
        [cmd] if cmd == "--help" || cmd == "-h" => writeln!(io::stdout(), "{USAGE}")?,
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
