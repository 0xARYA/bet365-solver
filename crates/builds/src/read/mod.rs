//! Reads a build's values out of a script.

mod error;
#[cfg(test)]
mod tests;
mod values;

use analyzer::Analysis;
use anyhow::Result;
use disassembler::Program;
use extractor::Registers;

pub use error::BuildError;

use crate::Build;

impl Build {
    /// Reads the values out of the script, as served.
    ///
    /// Each value is found by the code that uses it. Code that changes elsewhere goes
    /// unnoticed, so check the first headers of a new build against the site.
    pub fn from_script(script: &str) -> Result<Self, BuildError> {
        Self::read(script).map_err(BuildError)
    }

    fn read(script: &str) -> Result<Self> {
        let machine = extractor::extract(script)?;
        let program = disassembler::disassemble(&machine)?;
        Self::from_program(&program, &machine.registers)
    }

    fn from_program(program: &Program, registers: &Registers) -> Result<Self> {
        values::find(&Analysis::new(program, registers)?)
    }
}
