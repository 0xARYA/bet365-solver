//! Runs every stage on the captured builds.

mod decompiler;
mod disassembler;
mod extractor;
mod lifter;

use cli::Pipeline;

fn pipeline(name: &str) -> Pipeline {
    let path = format!(
        "{}/../../captures/2026-12-25/{name}.js",
        env!("CARGO_MANIFEST_DIR")
    );
    Pipeline::new(&std::fs::read_to_string(path).unwrap()).unwrap()
}
