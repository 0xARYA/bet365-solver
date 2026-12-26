//! Recognises the implemented algorithms by everything in a program but its build's values.

use analyzer::{Analysis, Constant, Function, Operand, Outcome, Source};
use anyhow::Result;
use disassembler::{Address, Instruction};
use sha2::{Digest, Sha256};

use crate::Script;

/// Fingerprints of the implemented algorithms.
const CASINO_SHAPE: &str = "1753c5cf2f5deff88296e8e989580fa680acb61773c593909aa6e877e02e98f7";
const MEMBERS_SHAPE: &str = "6a2e48a201c2d3edfd47b8f1d3798081636425fd8e0971ee6e8e206262e59922";
const SPORTSBOOK_SHAPE: &str = "227d69b8885fc5c1173ad6600b0fa0f3b949123f2ee38d10400750cd6ec722d8";

pub fn implemented(digest: &str) -> Option<Script> {
    match digest {
        CASINO_SHAPE => Some(Script::Casino),
        MEMBERS_SHAPE => Some(Script::Members),
        SPORTSBOOK_SHAPE => Some(Script::Sportsbook),
        _ => None,
    }
}

/// `places` are the operands to leave out, sorted.
pub fn digest(
    analysis: &Analysis,
    places: &[Operand],
    fixed_tables: &[Vec<u32>],
) -> Result<String> {
    let mut shape = Shape {
        analysis,
        places,
        numbers: vec![0; analysis.variable_count()],
        numbered: 0,
        hasher: Sha256::new(),
        pending: Vec::with_capacity(FLUSH_AT + 1024),
    };

    for table in fixed_tables {
        shape.count(table.len());
        for element in table {
            shape.pending.extend(element.to_le_bytes());
        }
        shape.flush();
    }
    for function in analysis.functions() {
        shape.function(function)?;
    }
    shape.flush();

    let digest = shape.hasher.finalize();
    Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

const FLUSH_AT: usize = 4096;

/// The whole program in order. Variables are numbered by first use and jump targets by
/// position, since registers and addresses move on every rebuild. Constants stand where
/// they are used, whichever way they got there.
struct Shape<'c> {
    analysis: &'c Analysis<'c>,
    /// Of the build's values, sorted.
    places: &'c [Operand],
    /// Of each variable, from 1; 0 until it is used.
    numbers: Vec<u32>,
    numbered: u32,
    hasher: Sha256,
    pending: Vec<u8>,
}

impl Shape<'_> {
    fn function(&mut self, function: &Function) -> Result<()> {
        self.tag(b'F');
        self.count(function.parameters.len());

        for index in function.body.clone() {
            if function.paths.label(index).is_some() {
                self.tag(b'L');
            }
            self.instruction(index, function)?;
            if self.pending.len() >= FLUSH_AT {
                self.flush();
            }
        }
        Ok(())
    }

    fn instruction(&mut self, index: usize, function: &Function) -> Result<()> {
        let instruction = self.analysis.instruction(index);
        let assigned = Operand::new(index, 0);
        if instruction.written().is_some() && self.analysis.constant(assigned).is_some() {
            return Ok(());
        }

        self.tag(kind(instruction));
        let operands = self.analysis.operands(index);
        self.count(operands.clone().count());
        operands.for_each(|operand| self.operand(operand));
        self.detail(index, instruction);
        self.destination(index, instruction, function)
    }

    /// What an instruction does beyond its kind and operands.
    fn detail(&mut self, index: usize, instruction: &Instruction) {
        match instruction {
            Instruction::Load { .. } => {
                let hidden = self.is_hidden(Operand::new(index, 0));
                match self.analysis.assigned_constant(index) {
                    Some(constant) if !hidden => self.constant(constant),
                    _ => self.tag(b'?'),
                }
            }
            Instruction::Binary { op, .. } => self.tag(*op as u8),
            Instruction::Branch { when, .. } => self.tag(u8::from(*when)),
            Instruction::CallVm { .. } => {
                let kept = self.analysis.outcome(index) == Outcome::Kept;
                self.tag(u8::from(!kept));
            }
            _ => {}
        }
    }

    fn destination(
        &mut self,
        index: usize,
        instruction: &Instruction,
        function: &Function,
    ) -> Result<()> {
        if let Some((entry, parameters)) = entered(instruction) {
            self.count(self.analysis.function_at(entry)?);
            self.count(parameters);
            return Ok(());
        }
        let target = function.paths.target(index);
        let label = target.and_then(|target| function.paths.label(target));
        self.count(label.map_or(0, |label| label + 1));
        Ok(())
    }

    fn is_hidden(&self, operand: Operand) -> bool {
        self.places.binary_search(&operand).is_ok()
    }

    fn operand(&mut self, operand: Operand) {
        if self.is_hidden(operand) {
            return self.tag(b'?');
        }
        if let Some(constant) = self.analysis.constant(operand) {
            return self.constant(constant);
        }

        let variable = self.analysis.variable(operand);
        match self.analysis.source(variable) {
            Source::Window => self.tag(b'w'),
            Source::This => self.tag(b't'),
            _ => {
                let number = &mut self.numbers[variable as usize];
                if *number == 0 {
                    self.numbered += 1;
                    *number = self.numbered;
                }
                let number = *number as usize;
                self.tag(b'v');
                self.count(number);
            }
        }
    }

    fn constant(&mut self, constant: Constant) {
        match constant {
            Constant::Undefined => self.tag(b'u'),
            Constant::Number(number) => {
                self.tag(b'n');
                self.pending.extend(number.to_le_bytes());
            }
            Constant::Text(text) => {
                self.tag(b's');
                self.count(text.len());
                self.pending.extend(text.as_bytes());
            }
        }
    }

    fn tag(&mut self, tag: u8) {
        self.pending.push(tag);
    }

    fn count(&mut self, count: usize) {
        self.pending.extend((count as u32).to_le_bytes());
    }

    fn flush(&mut self) {
        self.hasher.update(&self.pending);
        self.pending.clear();
    }
}

/// The function an instruction enters, and with how many parameters.
fn entered(instruction: &Instruction) -> Option<(Address, usize)> {
    match instruction {
        Instruction::CallVm {
            entry, arguments, ..
        } => Some((*entry, arguments.len())),
        Instruction::Closure {
            entry, parameters, ..
        } => Some((*entry, parameters.len())),
        _ => None,
    }
}

fn kind(instruction: &Instruction) -> u8 {
    match instruction {
        Instruction::Load { .. } => 0,
        Instruction::Array { .. } => 1,
        Instruction::Move { .. } => 2,
        Instruction::Eval { .. } => 3,
        Instruction::Get { .. } => 4,
        Instruction::Set { .. } => 5,
        Instruction::Binary { .. } => 6,
        Instruction::Call { .. } => 7,
        Instruction::New { .. } => 8,
        Instruction::Closure { .. } => 9,
        Instruction::CallVm { .. } => 10,
        Instruction::Return { .. } => 11,
        Instruction::Jump { .. } => 12,
        Instruction::Branch { .. } => 13,
        Instruction::Throw { .. } => 14,
        Instruction::Exit => 15,
        Instruction::Try { .. } => 16,
        Instruction::EndRegion => 17,
    }
}
