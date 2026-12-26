//! Finds calls whose result may never reach the register it is assigned to.
//!
//! On return the interpreter first stores the result in the caller's frame, then copies over
//! every register shared so far. It forgets those only once the outermost call returns, so
//! whether `x = f(x)` works depends on the registers a build happens to use.

use anyhow::Result;
use disassembler::{Instruction, Program, Register};

use crate::functions::{Function, index_of, position};
use crate::paths::ends_path;
use crate::register_set::RegisterSet;

/// What becomes of the result of a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Kept,
    /// Overwritten on some of the paths leading to the call.
    Uncertain,
    Lost,
}

/// The calls whose result is not simply kept.
pub struct LostResults {
    /// By index of the call, in order.
    calls: Vec<(usize, Outcome)>,
}

impl LostResults {
    /// Whether the result of a call reaches the register it is assigned to.
    pub fn outcome(&self, call: usize) -> Outcome {
        let position = self.calls.binary_search_by_key(&call, |(call, _)| *call);
        position.map_or(Outcome::Kept, |position| self.calls[position].1)
    }
}

pub fn lost_results(program: &Program, functions: &[Function]) -> Result<LostResults> {
    let steps: Result<Vec<_>> = functions
        .iter()
        .map(|function| steps(program, functions, function))
        .collect();
    let mut sharing = Sharing {
        steps: steps?,
        added: vec![Shared::default(); functions.len()],
        entered: vec![None; functions.len()],
        lost: Vec::new(),
    };

    while sharing.changes(|sharing, at| {
        sharing.added[at] = sharing.walk(at, Shared::default());
    }) {}
    sharing.entered.fill(None);
    while sharing.changes(|sharing, at| {
        // The page calls the functions that no call enters, with nothing shared yet.
        sharing.walk(at, sharing.entered[at].unwrap_or_default());
    }) {}

    sharing.lost.sort_unstable_by_key(|(call, _)| *call);
    Ok(LostResults {
        calls: sharing.lost,
    })
}

/// Registers shared since the outermost call began, over the paths leading to one point.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Shared {
    always: RegisterSet,
    /// Includes those of `always`.
    sometimes: RegisterSet,
}

impl Shared {
    fn and(self, added: Self) -> Self {
        Self {
            always: self.always.union(added.always),
            sometimes: self.sometimes.union(added.sometimes),
        }
    }

    fn or(self, other: Self) -> Self {
        Self {
            always: self.always.intersection(other.always),
            sometimes: self.sometimes.union(other.sometimes),
        }
    }

    fn outcome(self, register: Register) -> Outcome {
        if self.always.contains(register) {
            Outcome::Lost
        } else if self.sometimes.contains(register) {
            Outcome::Uncertain
        } else {
            Outcome::Kept
        }
    }
}

/// Takes in what is shared on one more path.
fn merge(known: &mut Option<Shared>, other: Shared) {
    *known = Some(known.map_or(other, |known| known.or(other)));
}

/// The parts of a function that matter to sharing.
enum Step {
    Label(usize),
    /// May continue at the label.
    Lead(usize),
    /// Continues only at labels led to before.
    End,
    Call {
        index: usize,
        into: Register,
        callee: usize,
    },
    Return(Shared),
}

fn steps(program: &Program, functions: &[Function], function: &Function) -> Result<Vec<Step>> {
    let paths = &function.paths;
    let mut steps = Vec::new();

    for index in function.body.clone() {
        let (_, instruction) = &program.instructions[index];
        let first_step = steps.len();

        steps.extend(paths.label(index).map(Step::Label));
        match instruction {
            Instruction::CallVm { into, entry, .. } => steps.push(Step::Call {
                index,
                into: *into,
                callee: position(functions, index_of(program, *entry)?)?,
            }),
            Instruction::Return { shared, .. } => {
                let shared = shared.iter().copied().collect();
                steps.push(Step::Return(Shared {
                    always: shared,
                    sometimes: shared,
                }));
            }
            _ => {}
        }

        // Nothing else can bring a handler anything new.
        let may_raise = steps.len() > first_step || matches!(instruction, Instruction::Try { .. });
        let handlers = paths.handlers(index).filter(|_| may_raise);
        let targets = paths.target(index).into_iter().chain(handlers);
        steps.extend(
            targets
                .filter_map(|target| paths.label(target))
                .map(Step::Lead),
        );
        if ends_path(instruction) {
            steps.push(Step::End);
        }
    }
    Ok(steps)
}

struct Sharing {
    /// Of each function.
    steps: Vec<Vec<Step>>,
    /// What calling each function shares.
    added: Vec<Shared>,
    /// What is shared already when each function is called.
    entered: Vec<Option<Shared>>,
    lost: Vec<(usize, Outcome)>,
}

impl Sharing {
    /// Visits every function, and tells whether that taught anything new.
    fn changes(&mut self, visit: impl Fn(&mut Self, usize)) -> bool {
        let before = (self.added.clone(), self.entered.clone());
        self.lost.clear();
        for at in 0..self.steps.len() {
            visit(self, at);
        }
        before.0 != self.added || before.1 != self.entered
    }

    /// Follows what is shared through the function, and returns what is by its end.
    fn walk(&mut self, at: usize, entered: Shared) -> Shared {
        let mut arriving: Vec<Option<Shared>> = Vec::new();
        let mut returned = None;
        let first_lost = self.lost.len();

        let mut settled = false;
        while !settled {
            settled = true;
            self.lost.truncate(first_lost);
            // Nothing is known where no path leads.
            let mut current = Some(entered);
            let mut passed = 0;

            for step in &self.steps[at] {
                let shared = current.unwrap_or_default();
                match *step {
                    Step::Label(label) => {
                        if let Some(earlier) = arriving.get(label).copied().flatten() {
                            merge(&mut current, earlier);
                        }
                        passed = label + 1;
                    }
                    Step::Lead(label) => {
                        if arriving.len() <= label {
                            arriving.resize(label + 1, None);
                        }
                        let before = arriving[label];
                        merge(&mut arriving[label], shared);
                        settled &= label >= passed || arriving[label] == before;
                    }
                    Step::End => current = None,
                    Step::Return(list) => merge(&mut returned, shared.and(list)),
                    Step::Call {
                        index,
                        into,
                        callee,
                    } => {
                        merge(&mut self.entered[callee], shared);
                        let after = shared.and(self.added[callee]);
                        let outcome = after.outcome(into);
                        if outcome != Outcome::Kept {
                            self.lost.push((index, outcome));
                        }
                        // The first function makes the outermost calls.
                        current = Some(if at == 0 { shared } else { after });
                    }
                }
            }
        }
        returned.unwrap_or_default()
    }
}
