//! Reads a build's values out of a script, after checking that nothing else has changed.

mod error;
mod shape;
#[cfg(test)]
mod tests;
mod values;

use analyzer::Analysis;
use disassembler::Program;
use extractor::Registers;

use values::Values;

pub use error::BuildError;

use crate::Build;

impl Build {
    /// Reads the values out of the script, as served.
    ///
    /// Fails when the script is no longer the algorithm implemented here, apart from these
    /// values; a `Build` is never returned on a guess.
    pub fn from_script(script: &str) -> Result<Self, BuildError> {
        let machine = extractor::extract(script).map_err(BuildError::Unreadable)?;
        let program = disassembler::disassemble(&machine).map_err(BuildError::Unreadable)?;
        Self::from_program(&program, &machine.registers)
    }

    fn from_program(program: &Program, registers: &Registers) -> Result<Self, BuildError> {
        let analysis = Analysis::new(program, registers).map_err(BuildError::Unreadable)?;
        let values = Values::find(&analysis).map_err(BuildError::MissingValue)?;

        let shape = shape::digest(&analysis, &values.places, &values.fixed_tables)
            .map_err(BuildError::Unreadable)?;
        let Some(script) = shape::implemented(&shape) else {
            return Err(BuildError::AlgorithmChanged { shape });
        };

        Ok(Self {
            script,
            key: values.key,
            prefix: values.prefix,
            filler: values.filler,
            mix_table: values.mix_table,
            stamps: values.stamps,
            window_salt: values.window_salt,
        })
    }
}
