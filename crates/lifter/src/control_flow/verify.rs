//! Checks that every recovered statement leads where its bytecode leads.

use anyhow::{Result, bail, ensure};
use disassembler::{Address, Instruction, Program};

use super::{Block, Statement, Structure, structure::Loop};

/// Stands for "nowhere": the successor of a function's end.
const NOWHERE: Address = Address::MAX;

pub fn verify(program: &Program, structure: &Structure) -> Result<()> {
    let verifier = Verifier { program };

    for function in &structure.functions {
        verifier.block(&function.body, NOWHERE, None)?;
    }
    Ok(())
}

struct Verifier<'a> {
    program: &'a Program,
}

impl Verifier<'_> {
    fn block(&self, block: &Block, follow: Address, enclosing: Option<Loop>) -> Result<()> {
        for (position, statement) in block.iter().enumerate() {
            let next = entry(&block[position + 1..], follow, enclosing);
            self.statement(statement, next, enclosing)?;
        }
        Ok(())
    }

    fn statement(
        &self,
        statement: &Statement,
        next: Address,
        enclosing: Option<Loop>,
    ) -> Result<()> {
        match statement {
            Statement::Instruction(address, instruction) => {
                if falls_through(instruction) {
                    self.same(*address, self.after(*address), next)?;
                }
            }

            Statement::If {
                address,
                negated,
                then,
                otherwise,
                ..
            } => {
                let Some(Instruction::Branch { when, target, .. }) = self.instruction(*address)
                else {
                    bail!("{address:#x} is not a branch");
                };
                let (to_then, to_otherwise) = if negated == when {
                    (self.after(*address), *target)
                } else {
                    (*target, self.after(*address))
                };

                self.same(*address, to_then, entry(then, next, enclosing))?;
                self.same(*address, to_otherwise, entry(otherwise, next, enclosing))?;
                self.block(then, next, enclosing)?;
                self.block(otherwise, next, enclosing)?;
            }

            Statement::Loop { head, body } => {
                let inner = Loop {
                    head: *head,
                    exit: next,
                };
                self.block(body, *head, Some(inner))?;
            }

            Statement::Try {
                address,
                body,
                catch,
                finally,
                ..
            } => {
                let Some(&Instruction::Try {
                    catch: catch_start,
                    finally: finally_start,
                    resume,
                    ..
                }) = self.instruction(*address)
                else {
                    bail!("{address:#x} is not a try");
                };

                self.region(body, self.after(*address), catch_start, enclosing)?;
                self.region(catch, catch_start, finally_start, enclosing)?;
                self.region(finally, finally_start, resume, enclosing)?;
                self.same(*address, resume, next)?;
            }

            Statement::Break | Statement::Continue => {}
        }
        Ok(())
    }

    /// A region starts at `start` and runs into the region end just before `following`.
    fn region(
        &self,
        block: &Block,
        start: Address,
        following: Address,
        enclosing: Option<Loop>,
    ) -> Result<()> {
        let end = self
            .program
            .index_of(following)
            .and_then(|index| index.checked_sub(1))
            .map_or(NOWHERE, |index| self.program.instructions[index].0);

        self.same(start, start, entry(block, end, enclosing))?;
        self.block(block, end, enclosing)
    }

    fn same(&self, at: Address, bytecode: Address, recovered: Address) -> Result<()> {
        let (bytecode, recovered) = (self.landing(bytecode), self.landing(recovered));

        ensure!(
            bytecode == recovered,
            "{at:#x} leads to {bytecode:#x} in the bytecode but to {recovered:#x} once structured"
        );
        Ok(())
    }

    /// Follows unconditional jumps to the instruction that finally runs.
    fn landing(&self, mut address: Address) -> Address {
        for _ in 0..self.program.instructions.len() {
            match self.instruction(address) {
                Some(Instruction::Jump { target }) => address = *target,
                _ => break,
            }
        }
        address
    }

    fn after(&self, address: Address) -> Address {
        self.program
            .index_of(address)
            .and_then(|index| self.program.instructions.get(index + 1))
            .map_or(NOWHERE, |(address, _)| *address)
    }

    fn instruction(&self, address: Address) -> Option<&Instruction> {
        let index = self.program.index_of(address)?;
        Some(&self.program.instructions[index].1)
    }
}

/// The first address a block runs, or `follow` when it is empty.
fn entry(block: &[Statement], follow: Address, enclosing: Option<Loop>) -> Address {
    match block.first() {
        None => follow,
        Some(Statement::Break) => enclosing.map_or(NOWHERE, |enclosing| enclosing.exit),
        Some(Statement::Continue) => enclosing.map_or(NOWHERE, |enclosing| enclosing.head),
        Some(
            Statement::Instruction(address, _)
            | Statement::If { address, .. }
            | Statement::Try { address, .. }
            | Statement::Loop { head: address, .. },
        ) => *address,
    }
}

fn falls_through(instruction: &Instruction) -> bool {
    !matches!(instruction, Instruction::Return { .. } | Instruction::Exit)
}
