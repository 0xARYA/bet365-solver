//! Splits a disassembled program into functions and replaces their jumps with
//! `if`, `loop` and `try` statements.

mod structure;
#[cfg(test)]
mod tests;
mod verify;

use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use disassembler::{Address, Instruction, Program, Register};

#[derive(Debug)]
pub struct Structure {
    /// In address order; includes functions that nothing calls.
    pub functions: Vec<Function>,
}

#[derive(Debug)]
pub struct Function {
    pub entry: Address,
    pub body: Block,
}

pub type Block = Vec<Statement>;

impl Structure {
    /// Drops the functions the program can never enter.
    pub fn without_unreachable(mut self) -> Self {
        let entered: BTreeMap<Address, Vec<Address>> = self
            .functions
            .iter()
            .map(|function| (function.entry, entries(&function.body)))
            .collect();

        let mut reachable = BTreeSet::new();
        let mut pending: Vec<Address> = self
            .functions
            .first()
            .map(|main| main.entry)
            .into_iter()
            .collect();

        while let Some(function) = pending.pop() {
            if reachable.insert(function) {
                pending.extend(&entered[&function]);
            }
        }

        self.functions
            .retain(|function| reachable.contains(&function.entry));
        self
    }
}

/// The functions a block calls or creates closures of.
fn entries(block: &Block) -> Vec<Address> {
    block
        .iter()
        .flat_map(|statement| match statement {
            Statement::Instruction(
                _,
                Instruction::CallVm { entry, .. } | Instruction::Closure { entry, .. },
            ) => vec![*entry],
            other => other.blocks().into_iter().flat_map(entries).collect(),
        })
        .collect()
}

#[derive(Debug)]
pub enum Statement {
    Instruction(Address, Instruction),
    /// `then` runs when the truthiness of `condition` differs from `negated`.
    If {
        address: Address,
        condition: Register,
        negated: bool,
        then: Block,
        otherwise: Block,
    },
    Loop {
        head: Address,
        body: Block,
    },
    Break,
    Continue,
    Try {
        address: Address,
        error: Register,
        body: Block,
        catch: Block,
        finally: Block,
    },
}

impl Statement {
    /// The blocks nested directly inside this statement.
    pub fn blocks(&self) -> Vec<&Block> {
        match self {
            Self::If {
                then, otherwise, ..
            } => vec![then, otherwise],
            Self::Loop { body, .. } => vec![body],
            Self::Try {
                body,
                catch,
                finally,
                ..
            } => vec![body, catch, finally],
            Self::Instruction(..) | Self::Break | Self::Continue => vec![],
        }
    }
}

pub fn recover(program: &Program) -> Result<Structure> {
    let structure = Structure {
        functions: structure::functions(program)?,
    };

    verify::verify(program, &structure)?;
    Ok(structure)
}
