//! Follows the values in a function's registers from where they are assigned to where they
//! are used, and gives each register its variable at every instruction.

use disassembler::{Instruction, Program, Register};

use crate::functions::Function;
use crate::links::Links;
use crate::paths::{Paths, ends_path};
use crate::register_set::RegisterSet;
use crate::variables::Variable;

/// A place jumps lead to.
#[derive(Default, Clone, Copy)]
struct Label {
    /// Registers whose value is still used from here on.
    live: RegisterSet,
    /// Variable of the first of those registers here; the others follow.
    first: Variable,
}

impl Label {
    fn variables(self) -> impl Iterator<Item = (Register, Variable)> {
        self.live.iter().zip(self.first..)
    }
}

pub struct Flow<'p> {
    program: &'p Program,
    pub links: Links,
    /// Of each operand: for every instruction the register it writes, then those it reads.
    pub operands: Vec<Variable>,
    /// Position of each instruction's first operand, and one past the last.
    pub first_operand: Vec<u32>,
    /// Of the current function, as its paths number them.
    labels: Vec<Label>,
}

impl<'p> Flow<'p> {
    pub fn new(program: &'p Program, links: Links) -> Self {
        let instructions = program.instructions.len();
        Self {
            program,
            links,
            operands: Vec::with_capacity(instructions * 4),
            first_operand: vec![0; instructions + 1],
            labels: Vec::new(),
        }
    }

    /// `names` holds the variables the function shares with others, by register.
    pub fn function(&mut self, function: &Function, names: &[Variable; 256]) {
        let private = function.own.without(function.captured);

        self.labels.clear();
        self.labels
            .resize(function.paths.labels.len(), Label::default());
        while self.spread_liveness(function, private) {}

        for label in &mut self.labels {
            label.first = self.links.add_many(label.live.len());
        }
        self.link(function, private, *names);
    }

    /// Walks the function once from its end, and tells whether any label changed.
    fn spread_liveness(&mut self, function: &Function, private: RegisterSet) -> bool {
        let paths = &function.paths;
        let mut changed = false;
        let mut live = RegisterSet::default();
        let mut labels = paths.labels.iter().enumerate().rev().peekable();

        for index in function.body.clone().rev() {
            let (_, instruction) = &self.program.instructions[index];
            if ends_path(instruction) {
                live = RegisterSet::default();
            }
            if let Some(target) = paths.target(index) {
                live = live.union(self.label(paths, target).live);
            }

            if let Some(register) = assigned(instruction) {
                live.remove(register);
            }
            let read: RegisterSet = instruction.read().into_iter().collect();
            live = live.union(read.intersection(private));
            for handler in paths.handlers(index) {
                live = live.union(self.label(paths, handler).live);
            }
            if let Some(region) = paths.caught(index) {
                live.remove(region.error);
            }

            if let Some((label, _)) = labels.next_if(|(_, label)| **label == index) {
                changed |= self.labels[label].live != live;
                self.labels[label].live = live;
            }
        }
        changed
    }

    /// Walks the function in order, naming each operand and joining what meets at a label.
    fn link(&mut self, function: &Function, private: RegisterSet, mut names: [Variable; 256]) {
        let paths = &function.paths;
        for register in private.iter() {
            names[usize::from(register)] = self.links.add();
        }

        let mut reachable = true;
        let mut labels = paths.labels.iter().enumerate().peekable();
        for index in function.body.clone() {
            if let Some((label, _)) = labels.next_if(|(_, label)| **label == index) {
                let label = self.labels[label];
                if reachable {
                    self.join_all(label, &names);
                }
                for (register, variable) in label.variables() {
                    names[usize::from(register)] = variable;
                }
                reachable = true;
            }
            if let Some(region) = paths.caught(index) {
                let error = self.operands[self.first_operand[region.start] as usize];
                names[usize::from(region.error)] = error;
            }

            let (_, instruction) = &self.program.instructions[index];
            self.first_operand[index] = self.operands.len() as u32;
            self.name_operands(instruction, private, &names);
            if let Some(register) = assigned(instruction) {
                let variable = self.operands[self.first_operand[index] as usize];
                names[usize::from(register)] = variable;
                for handler in paths.handlers(index) {
                    self.join_one(self.label(paths, handler), register, variable);
                }
            }

            if let Some(target) = paths.target(index) {
                self.join_all(self.label(paths, target), &names);
            }
            reachable &= !ends_path(instruction);
        }
        self.first_operand[function.body.end] = self.operands.len() as u32;
    }

    fn name_operands(
        &mut self,
        instruction: &Instruction,
        private: RegisterSet,
        names: &[Variable; 256],
    ) {
        let name = |register: &Register| names[usize::from(*register)];

        if let Some(register) = instruction.written() {
            let variable = if private.contains(register) {
                self.links.add()
            } else {
                name(&register)
            };
            self.operands.push(variable);
        }
        self.operands.extend(instruction.read().iter().map(name));
        if let Instruction::Return { shared, .. } = instruction {
            self.operands.extend(shared.iter().map(name));
        }
    }

    fn label(&self, paths: &Paths, index: usize) -> Label {
        self.labels[paths.label(index).expect("every target has a label")]
    }

    fn join_all(&mut self, label: Label, names: &[Variable; 256]) {
        for (register, variable) in label.variables() {
            self.links.join(variable, names[usize::from(register)]);
        }
    }

    fn join_one(&mut self, label: Label, register: Register, variable: Variable) {
        let known = label.variables().find(|(live, _)| *live == register);
        if let Some((_, known)) = known {
            self.links.join(known, variable);
        }
    }
}

/// The register an instruction assigns before the next one. The error of a `try` is assigned
/// only once its catch starts.
fn assigned(instruction: &Instruction) -> Option<Register> {
    match instruction {
        Instruction::Try { .. } => None,
        _ => instruction.written(),
    }
}
