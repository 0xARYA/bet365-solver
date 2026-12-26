//! Where control can go inside one function.

use std::ops::Range;

use anyhow::{Context, Result, ensure};
use disassembler::{Instruction, Program, Register};

use crate::functions::index_of;

/// Where control can go inside one function. Everything here is by instruction index.
pub struct Paths {
    /// Each instruction that leads elsewhere than to the next one, with where to; in order.
    jumps: Vec<(usize, usize)>,
    /// Where jumps, handlers and the ends of regions lead; in order.
    pub(crate) labels: Vec<usize>,
    regions: Vec<Region>,
}

/// The instructions of one `try`. Its three parts follow each other.
#[derive(Clone, Copy)]
pub struct Region {
    pub start: usize,
    pub catch: usize,
    finally: usize,
    resume: usize,
    pub error: Register,
}

impl Paths {
    pub(crate) fn read(program: &Program, body: &Range<usize>) -> Result<Self> {
        let mut paths = Self {
            jumps: Vec::new(),
            labels: Vec::new(),
            regions: Vec::new(),
        };

        for index in body.clone() {
            match program.instructions[index].1 {
                Instruction::Jump { target } | Instruction::Branch { target, .. } => {
                    paths.jumps.push((index, index_of(program, target)?));
                }
                Instruction::Try {
                    error,
                    catch,
                    finally,
                    resume,
                } => paths.regions.push(Region {
                    start: index,
                    catch: index_of(program, catch)?,
                    finally: index_of(program, finally)?,
                    resume: index_of(program, resume)?,
                    error,
                }),
                Instruction::EndRegion => {
                    let innermost = paths
                        .regions
                        .iter()
                        .rfind(|region| index < region.resume)
                        .context("region end outside a try")?;
                    paths.jumps.push((index, innermost.continuation(index)));
                }
                _ => {}
            }
        }

        let handlers = paths.regions.iter().flat_map(|r| [r.catch, r.finally]);
        let targets = paths.jumps.iter().map(|&(_, target)| target);
        paths.labels = targets.chain(handlers).collect();
        paths.labels.sort_unstable();
        paths.labels.dedup();

        let within = paths.labels.iter().all(|label| body.contains(label));
        ensure!(within, "jump out of the function at {}", body.start);
        Ok(paths)
    }

    /// Where the instruction leads, other than to the next one.
    pub fn target(&self, index: usize) -> Option<usize> {
        let position = self.jumps.binary_search_by_key(&index, |&(from, _)| from);
        position.ok().map(|position| self.jumps[position].1)
    }

    /// Where errors raised by the instruction lead.
    pub(crate) fn handlers(&self, index: usize) -> impl Iterator<Item = usize> {
        let regions = self.regions.iter();
        regions.filter_map(move |region| region.handler(index))
    }

    /// The `try` whose catch starts at the instruction.
    pub(crate) fn caught(&self, index: usize) -> Option<&Region> {
        self.regions.iter().find(|region| region.catch == index)
    }

    /// The position of a label among those of the function.
    pub fn label(&self, index: usize) -> Option<usize> {
        self.labels.binary_search(&index).ok()
    }
}

impl Region {
    fn handler(&self, index: usize) -> Option<usize> {
        if (self.start..self.catch).contains(&index) {
            Some(self.catch)
        } else if (self.catch..self.finally).contains(&index) {
            Some(self.finally)
        } else {
            None
        }
    }

    /// Where the part ending at `index` continues.
    fn continuation(&self, index: usize) -> usize {
        if index < self.finally {
            self.finally
        } else {
            self.resume
        }
    }
}

/// Whether the next instruction is reached only through a label. A throw is no such end:
/// outside a `try` the interpreter discards the error and carries on.
pub fn ends_path(instruction: &Instruction) -> bool {
    matches!(
        instruction,
        Instruction::Jump { .. }
            | Instruction::Return { .. }
            | Instruction::Exit
            | Instruction::EndRegion
    )
}
