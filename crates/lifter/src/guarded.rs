//! Finds where an error reaches a `catch` instead of being discarded.
//!
//! The interpreter discards any error raised outside a `try` body and carries on with the
//! next instruction. Functions called from a `try` body inherit its behaviour; `catch` and
//! `finally` blocks, and closures called by the page, do not.

use std::collections::{BTreeMap, BTreeSet};

use disassembler::{Address, Instruction};

use crate::control_flow::{Block, Statement, Structure};

/// The functions that may be running on behalf of a `try` body.
pub fn functions(structure: &Structure) -> BTreeSet<Address> {
    let mut guarded = BTreeSet::new();
    let mut unguarded = BTreeMap::new();

    for function in &structure.functions {
        let mut calls = Calls::default();
        calls.block(&function.body, false);

        guarded.extend(calls.guarded);
        unguarded.insert(function.entry, calls.unguarded);
    }

    let mut pending: Vec<Address> = guarded.iter().copied().collect();
    while let Some(function) = pending.pop() {
        let inheriting = unguarded.get(&function).into_iter().flatten();
        pending.extend(inheriting.filter(|callee| guarded.insert(**callee)));
    }
    guarded
}

#[derive(Default)]
struct Calls {
    guarded: Vec<Address>,
    /// Made outside any `try`, so they behave as their function was entered.
    unguarded: Vec<Address>,
}

impl Calls {
    fn block(&mut self, block: &Block, in_try: bool) {
        for statement in block {
            match statement {
                Statement::Instruction(_, Instruction::CallVm { entry, .. }) if in_try => {
                    self.guarded.push(*entry);
                }
                Statement::Instruction(_, Instruction::CallVm { entry, .. }) => {
                    self.unguarded.push(*entry);
                }
                Statement::Try { body, .. } => self.block(body, true),
                other => {
                    for inner in other.blocks() {
                        self.block(inner, in_try);
                    }
                }
            }
        }
    }
}
