use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail, ensure};
use disassembler::{Address, Instruction, Program, Register};

use super::{Block, Function, Statement};

/// Where `continue` and `break` lead inside the innermost loop.
#[derive(Debug, Clone, Copy)]
pub struct Loop {
    pub head: Address,
    pub exit: Address,
}

pub fn functions(program: &Program) -> Result<Vec<Function>> {
    let structurer = Structurer {
        program,
        loop_ends: loop_ends(program),
    };

    let functions = structurer.functions()?;
    check_entries(program, &functions)?;
    Ok(functions)
}

/// Maps each loop head to the index of the last jump back to it.
fn loop_ends(program: &Program) -> BTreeMap<Address, usize> {
    let mut ends = BTreeMap::new();

    for (index, (address, instruction)) in program.instructions.iter().enumerate() {
        if let Instruction::Jump { target } = instruction
            && target <= address
        {
            ends.insert(*target, index);
        }
    }
    ends
}

fn check_entries(program: &Program, functions: &[Function]) -> Result<()> {
    let entries: BTreeSet<Address> = functions.iter().map(|function| function.entry).collect();

    for (address, instruction) in &program.instructions {
        if let Instruction::CallVm { entry, .. } | Instruction::Closure { entry, .. } = instruction
        {
            ensure!(
                entries.contains(entry),
                "{address:#x} enters the middle of a function at {entry:#x}"
            );
        }
    }
    Ok(())
}

struct Structurer<'a> {
    program: &'a Program,
    loop_ends: BTreeMap<Address, usize>,
}

impl Structurer<'_> {
    fn functions(&self) -> Result<Vec<Function>> {
        let mut functions = Vec::new();
        let mut at = 0;

        while at < self.end() {
            let (function, next) = self.function(at)?;
            functions.push(function);
            at = next;
        }
        Ok(functions)
    }

    /// A function runs up to its first return or exit outside any nested block. A throw does
    /// not end it: outside a `try` the interpreter discards the error and carries on.
    fn function(&self, start: usize) -> Result<(Function, usize)> {
        let entry = self.address(start);
        let mut body = Block::new();
        let mut at = start;

        while at < self.end() {
            let (statement, next) = self
                .statement(at, self.end(), None)
                .with_context(|| format!("in function {entry:#x}"))?;
            let finished = leaves_function(&statement);

            body.push(statement);
            at = next;

            if finished {
                break;
            }
        }
        Ok((Function { entry, body }, at))
    }

    fn block(&self, start: usize, end: usize, enclosing: Option<Loop>) -> Result<Block> {
        let mut block = Block::new();
        let mut at = start;

        while at < end {
            let (statement, next) = self.statement(at, end, enclosing)?;
            block.push(statement);
            at = next;
        }

        ensure!(
            at == end,
            "statement crosses the block end at {:#x}",
            self.address(end)
        );
        Ok(block)
    }

    fn statement(
        &self,
        at: usize,
        end: usize,
        enclosing: Option<Loop>,
    ) -> Result<(Statement, usize)> {
        match self.loop_ends.get(&self.address(at)) {
            Some(&last) => self.looping(at, last, end),
            None => self.plain(at, end, enclosing),
        }
    }

    fn looping(&self, at: usize, last: usize, end: usize) -> Result<(Statement, usize)> {
        let head = self.address(at);
        ensure!(last < end, "loop at {head:#x} crosses its block end");

        let inner = Some(Loop {
            head,
            exit: self.address(last + 1),
        });

        let (first, next) = self.plain(at, last, inner)?;
        let mut body = vec![first];
        body.extend(self.block(next, last, inner)?);

        Ok((Statement::Loop { head, body }, last + 1))
    }

    fn plain(&self, at: usize, end: usize, enclosing: Option<Loop>) -> Result<(Statement, usize)> {
        let (address, instruction) = &self.program.instructions[at];

        match *instruction {
            Instruction::Branch {
                condition,
                when,
                target,
            } => self.branch(at, end, enclosing, condition, when, target),

            Instruction::Jump { target } => {
                let leave = leave(target, enclosing)
                    .with_context(|| format!("jump at {address:#x} fits no structure"))?;
                Ok((leave, at + 1))
            }

            Instruction::Try {
                error,
                catch,
                finally,
                resume,
            } => {
                let [catch, finally, resume] = [catch, finally, resume].map(|a| self.index(a));
                ensure!(
                    at < catch && catch < finally && finally < resume && resume <= end,
                    "try at {address:#x} has regions out of order"
                );

                let statement = Statement::Try {
                    address: *address,
                    error,
                    body: self.region(at + 1, catch, enclosing)?,
                    catch: self.region(catch, finally, enclosing)?,
                    finally: self.region(finally, resume, enclosing)?,
                };
                Ok((statement, resume))
            }

            Instruction::EndRegion => bail!("region end at {address:#x} outside a try"),

            _ => Ok((
                Statement::Instruction(*address, instruction.clone()),
                at + 1,
            )),
        }
    }

    fn branch(
        &self,
        at: usize,
        end: usize,
        enclosing: Option<Loop>,
        condition: Register,
        when: bool,
        target: Address,
    ) -> Result<(Statement, usize)> {
        let address = self.address(at);

        if let Some(leave) = leave(target, enclosing) {
            let statement = Statement::If {
                address,
                condition,
                negated: !when,
                then: vec![leave],
                otherwise: Block::new(),
            };
            return Ok((statement, at + 1));
        }

        let skipped_to = self.index(target);
        ensure!(
            at < skipped_to && skipped_to <= end,
            "branch at {address:#x} leaves its block"
        );

        let (then_end, otherwise_end) = match self.else_end(skipped_to, end, enclosing) {
            Some(otherwise_end) => (skipped_to - 1, otherwise_end),
            None => (skipped_to, skipped_to),
        };

        let statement = Statement::If {
            address,
            condition,
            negated: when,
            then: self.block(at + 1, then_end, enclosing)?,
            otherwise: self.block(skipped_to, otherwise_end, enclosing)?,
        };
        Ok((statement, otherwise_end))
    }

    /// An `else` exists when the block before it ends by jumping forward over it.
    fn else_end(&self, else_start: usize, end: usize, enclosing: Option<Loop>) -> Option<usize> {
        let (_, Instruction::Jump { target }) = self.program.instructions[else_start - 1] else {
            return None;
        };
        let else_end = self.program.index_of(target)?;

        let skips_forward = else_start < else_end && else_end <= end;
        (skips_forward && leave(target, enclosing).is_none()).then_some(else_end)
    }

    fn region(&self, start: usize, end: usize, enclosing: Option<Loop>) -> Result<Block> {
        let (address, last) = &self.program.instructions[end - 1];
        ensure!(
            matches!(last, Instruction::EndRegion),
            "region is not closed at {address:#x}"
        );

        self.block(start, end - 1, enclosing)
    }

    fn end(&self) -> usize {
        self.program.instructions.len()
    }

    fn address(&self, index: usize) -> Address {
        self.program
            .instructions
            .get(index)
            .map_or(Address::MAX, |(address, _)| *address)
    }

    fn index(&self, address: Address) -> usize {
        self.program.index_of(address).unwrap_or(self.end())
    }
}

fn leave(target: Address, enclosing: Option<Loop>) -> Option<Statement> {
    let enclosing = enclosing?;

    if target == enclosing.exit {
        Some(Statement::Break)
    } else if target == enclosing.head {
        Some(Statement::Continue)
    } else {
        None
    }
}

fn leaves_function(statement: &Statement) -> bool {
    matches!(
        statement,
        Statement::Instruction(_, Instruction::Return { .. } | Instruction::Exit)
    )
}
