use anyhow::Result;
use decompiler::Style;
use disassembler::Program;
use extractor::Machine;
use lifter::Function;

/// A script taken as far as disassembly. Later stages run on request, so one that does not
/// understand a new build leaves the earlier ones usable.
pub struct Pipeline {
    pub machine: Machine,
    pub program: Program,
}

impl Pipeline {
    pub fn new(script: &str) -> Result<Self> {
        let machine = extractor::extract(script)?;
        let program = disassembler::disassemble(&machine)?;

        Ok(Self { machine, program })
    }

    pub fn lifted(&self) -> Result<Function> {
        lifter::lift(&self.program, &self.machine.registers)
    }

    pub fn decompiled(&self) -> Result<String> {
        decompiler::decompile(&self.lifted()?, Style::Readable)
    }

    pub fn runnable(&self) -> Result<String> {
        let transcribed = lifter::transcribe(&self.program, &self.machine.registers)?;
        decompiler::decompile(&transcribed, Style::Runnable)
    }
}
