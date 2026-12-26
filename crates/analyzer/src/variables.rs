//! Tells which variable each operand of a program stands for.
//!
//! The compiler hands out registers afresh in every build and reuses them freely, so a
//! register number means nothing by itself. Within a function, two uses are of the same
//! variable when a value can flow from one assignment to both. Registers other functions
//! use are one variable throughout.

use anyhow::{Result, ensure};
use disassembler::Program;
use extractor::{Preset, Registers};

use crate::flow::Flow;
use crate::functions::Function;
use crate::links::Links;

pub type Variable = u32;

const NONE: u32 = u32::MAX;

/// Where the value of a variable comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Source {
    Unassigned,
    Window,
    This,
    Preset(Preset),
    /// The index of the only instruction that assigns it.
    Assigned(usize),
    /// Assigned in several places.
    Merged,
}

pub struct Variables {
    /// Of each operand: for every instruction the register it writes, then those it reads.
    operands: Vec<Variable>,
    /// Position of each instruction's first operand, and one past the last.
    first_operand: Vec<u32>,
    sources: Vec<Source>,
    /// Variables below this are special or used by several functions.
    first_private: Variable,
}

impl Variables {
    pub fn find(program: &Program, registers: &Registers, functions: &[Function]) -> Result<Self> {
        let mut links = Links::default();
        let mut sources = Vec::new();
        let mut names = [NONE; 256];

        let presets = registers.presets.iter();
        let special = presets
            .map(|(register, preset)| (*register, Source::Preset(*preset)))
            .chain([
                (registers.window, Source::Window),
                (registers.this, Source::This),
            ]);
        for (register, source) in special {
            names[usize::from(register)] = links.add();
            sources.push(source);
        }

        let names = shared_names(functions, names, &mut links);
        let first_private = links.len() as Variable;

        let mut flow = Flow::new(program, links);
        for (function, names) in functions.iter().zip(&names) {
            flow.function(function, names);
        }

        ensure!(
            !flow.operands.contains(&NONE),
            "a register is used that no function owns"
        );
        sources.resize(flow.links.len(), Source::Unassigned);
        let mut variables = Self {
            operands: flow.operands,
            first_operand: flow.first_operand,
            sources,
            first_private,
        };
        for operand in &mut variables.operands {
            *operand = flow.links.root(*operand);
        }
        variables.assign_sources(program, functions);
        Ok(variables)
    }

    pub fn len(&self) -> usize {
        self.sources.len()
    }

    /// The variable the instruction assigns, if any, followed by those it uses.
    pub fn of(&self, instruction: usize) -> &[Variable] {
        let first = self.first_operand[instruction] as usize;
        let end = self.first_operand[instruction + 1] as usize;
        &self.operands[first..end]
    }

    pub fn source(&self, variable: Variable) -> Source {
        self.sources[variable as usize]
    }

    /// Whether only one function uses it, so that every use follows the assignment.
    pub fn is_private(&self, variable: Variable) -> bool {
        variable >= self.first_private
    }

    fn assign_sources(&mut self, program: &Program, functions: &[Function]) {
        for index in functions.iter().flat_map(|function| function.body.clone()) {
            if program.instructions[index].1.written().is_some() {
                let variable = self.of(index)[0] as usize;
                self.sources[variable] = match self.sources[variable] {
                    Source::Unassigned => Source::Assigned(index),
                    _ => Source::Merged,
                };
            }
        }
    }
}

/// Which variable each register is in each function. Registers private to one are left out.
fn shared_names(
    functions: &[Function],
    special: [Variable; 256],
    links: &mut Links,
) -> Vec<[Variable; 256]> {
    let mut captured = vec![special; functions.len()];
    for (function, names) in functions.iter().zip(&mut captured) {
        for register in function.captured.iter() {
            names[usize::from(register)] = links.add();
        }
    }

    let names = functions.iter().map(|function| {
        let mut names = special;
        for register in function.own.union(function.outer).iter() {
            if let Some(owner) = function.owner(register) {
                names[usize::from(register)] = captured[owner][usize::from(register)];
            }
        }
        names
    });
    names.collect()
}
