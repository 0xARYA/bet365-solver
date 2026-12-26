use std::{env, ffi::OsString, fs, path::Path};

use anyhow::{Context, Result, bail};
use cli::Command;

const USAGE: &str = "usage: cli <disassemble|decompile|runnable> <script.js> <output>";

fn main() -> Result<()> {
    let arguments: Vec<OsString> = env::args_os().skip(1).collect();
    let [command, script, output] = arguments.as_slice() else {
        bail!(USAGE);
    };

    let command = command
        .to_str()
        .and_then(Command::from_name)
        .context(USAGE)?;

    run(command, Path::new(script), Path::new(output))
}

fn run(command: Command, script: &Path, output: &Path) -> Result<()> {
    let source =
        fs::read_to_string(script).with_context(|| format!("reading {}", script.display()))?;

    fs::write(output, command.run(&source)?)
        .with_context(|| format!("writing {}", output.display()))
}
