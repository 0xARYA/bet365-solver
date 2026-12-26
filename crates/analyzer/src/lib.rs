//! Resolves the registers of a disassembled program to variables and constants.
//!
//! Compilers hand out registers differently in every build. What this crate gives in their
//! place stays the same, so that code reading a program can go by what it does.

mod flow;
mod functions;
mod links;
mod paths;
mod register_set;
mod sharing;
mod variables;

use anyhow::Result;
use disassembler::{Address, BinaryOp, Instruction, Literal, Program};
use extractor::{Preset, Registers};

use variables::Variables;

pub use functions::Function;
pub use paths::Paths;
pub use register_set::RegisterSet;
pub use sharing::Outcome;
pub use variables::{Source, Variable};

/// A program with its registers resolved.
pub struct Analysis<'p> {
    program: &'p Program,
    functions: Vec<Function>,
    variables: Variables,
    lost_results: Vec<(usize, Outcome)>,
}

/// An operand: the instruction, and which of its registers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Operand {
    /// By index in the program.
    pub instruction: usize,
    /// The register it assigns comes first, if any, then those it uses.
    pub slot: usize,
}

impl Operand {
    pub fn new(instruction: usize, slot: usize) -> Self {
        Self { instruction, slot }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Constant<'p> {
    Undefined,
    Number(f64),
    Text(&'p str),
}

impl<'p> Analysis<'p> {
    pub fn new(program: &'p Program, registers: &Registers) -> Result<Self> {
        let mut special: RegisterSet = registers.presets.keys().copied().collect();
        for register in [registers.ip, registers.this, registers.window] {
            special.insert(register);
        }
        let functions = functions::find(program, special)?;
        let variables = Variables::find(program, registers, &functions)?;
        let lost_results = sharing::lost_results(program, &functions)?;

        Ok(Self {
            program,
            functions,
            lost_results,
            variables,
        })
    }

    /// Every instruction the program can reach, with its index.
    pub fn instructions(&self) -> impl Iterator<Item = (usize, &'p Instruction)> {
        let indices = self.functions.iter().flat_map(|f| f.body.clone());
        indices.map(|index| (index, self.instruction(index)))
    }

    /// The functions the program can enter, in address order.
    pub fn functions(&self) -> &[Function] {
        &self.functions
    }

    /// The position of the function at an address among [`functions`](Self::functions).
    pub fn function_at(&self, entry: Address) -> Result<usize> {
        functions::position(&self.functions, functions::index_of(self.program, entry)?)
    }

    /// Whether the result of a call reaches the register it is assigned to.
    pub fn outcome(&self, call: usize) -> Outcome {
        let position = self
            .lost_results
            .binary_search_by_key(&call, |(call, _)| *call);
        position.map_or(Outcome::Kept, |position| self.lost_results[position].1)
    }

    pub fn variable_count(&self) -> usize {
        self.variables.len()
    }

    pub fn operands(&self, instruction: usize) -> impl Iterator<Item = Operand> + Clone + use<> {
        let count = self.variables.of(instruction).len();
        (0..count).map(move |slot| Operand::new(instruction, slot))
    }

    pub fn source(&self, variable: Variable) -> Source {
        self.variables.source(variable)
    }

    pub fn instruction(&self, index: usize) -> &'p Instruction {
        &self.program.instructions[index].1
    }

    pub fn variable(&self, operand: Operand) -> Variable {
        self.variables.of(operand.instruction)[operand.slot]
    }

    /// The instruction that gives an operand its value, when there is only one.
    pub fn origin(&self, operand: Operand) -> Option<(usize, &'p Instruction)> {
        match self.variables.source(self.variable(operand)) {
            Source::Assigned(index) => Some((index, self.instruction(index))),
            _ => None,
        }
    }

    pub fn constant(&self, operand: Operand) -> Option<Constant<'p>> {
        self.constant_value(self.variable(operand))
    }

    /// The value of a variable that never has another. One used by several functions may be
    /// read before it is assigned, so it does not count.
    fn constant_value(&self, variable: Variable) -> Option<Constant<'p>> {
        match self.variables.source(variable) {
            Source::Preset(Preset::Undefined) => Some(Constant::Undefined),
            Source::Preset(Preset::Number(number)) => Some(Constant::Number(number.into())),
            Source::Assigned(index) if self.variables.is_private(variable) => {
                self.assigned_constant(index)
            }
            _ => None,
        }
    }

    /// The constant an instruction assigns.
    pub fn assigned_constant(&self, instruction: usize) -> Option<Constant<'p>> {
        match self.instruction(instruction) {
            Instruction::Load { value, .. } => Some(match value {
                Literal::Number(number) => Constant::Number(*number),
                Literal::String(text) => Constant::Text(text),
            }),
            Instruction::Move { .. } => self.constant(Operand::new(instruction, 1)),
            _ => None,
        }
    }

    pub fn text(&self, operand: Operand) -> Option<&'p str> {
        match self.constant(operand)? {
            Constant::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The two sides of the operation that computes an operand.
    pub fn sides(&self, operand: Operand, expected: BinaryOp) -> Option<[Operand; 2]> {
        let (index, instruction) = self.origin(operand)?;
        let is_expected = matches!(instruction, Instruction::Binary { op, .. } if *op == expected);
        is_expected.then(|| [1, 2].map(|slot| Operand::new(index, slot)))
    }
}
