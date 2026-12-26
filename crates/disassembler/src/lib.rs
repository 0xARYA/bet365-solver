//! Decodes a build's bytecode into instructions that no longer depend on that build's
//! opcode numbering, string key or instruction-pointer register.

mod decode;
mod instruction;
mod listing;

use anyhow::{Result, ensure};
use extractor::Machine;

pub use extractor::BinaryOp;
pub use instruction::{Address, Binding, Instruction, Literal, Register, RegisterList};
pub use listing::offset;

#[derive(Debug)]
pub struct Program {
    /// In address order.
    pub instructions: Vec<(Address, Instruction)>,
}

pub fn disassemble(machine: &Machine) -> Result<Program> {
    let program = Program {
        instructions: decode::decode(machine)?,
    };

    program.check_targets()?;
    Ok(program)
}

impl Program {
    pub fn index_of(&self, address: Address) -> Option<usize> {
        self.instructions
            .binary_search_by_key(&address, |(at, _)| *at)
            .ok()
    }

    pub fn targets(&self) -> impl Iterator<Item = Address> {
        self.instructions
            .iter()
            .flat_map(|(_, instruction)| instruction.targets())
    }

    fn check_targets(&self) -> Result<()> {
        for target in self.targets() {
            ensure!(
                self.index_of(target).is_some(),
                "target {target:#x} is inside an instruction"
            );
        }
        Ok(())
    }
}
