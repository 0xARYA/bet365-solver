//! Which variables may still be read after a point in a function.

use std::ops::BitOr;

use crate::tree::{Statement, Variable};

/// A set of one function's variables. Within a function each register stands for a single
/// variable, so a bit per register is enough, and copying the set costs next to nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Live([u64; 4]);

impl Live {
    pub fn contains(&self, variable: Variable) -> bool {
        let (word, bit) = Self::place(variable);
        self.0[word] & bit != 0
    }

    fn remove(&mut self, variable: Variable) {
        let (word, bit) = Self::place(variable);
        self.0[word] &= !bit;
    }

    fn place(variable: Variable) -> (usize, u64) {
        let register = usize::from(variable.register);
        (register / 64, 1 << (register % 64))
    }
}

impl Extend<Variable> for Live {
    fn extend<I: IntoIterator<Item = Variable>>(&mut self, variables: I) {
        for variable in variables {
            let (word, bit) = Self::place(variable);
            self.0[word] |= bit;
        }
    }
}

impl BitOr for Live {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(std::array::from_fn(|word| self.0[word] | other.0[word]))
    }
}

/// What is live at each place control can leave a block for.
#[derive(Debug, Clone, Copy, Default)]
pub struct Exits {
    pub after_break: Live,
    pub after_continue: Live,
    /// Live in the enclosing `catch`, so live wherever the `try` body can throw.
    pub thrown: Live,
}

pub fn before_block(block: &[Statement], after: &Live, exits: &Exits) -> Live {
    block.iter().rev().fold(*after, |live, statement| {
        before_statement(statement, &live, exits)
    })
}

pub fn before_statement(statement: &Statement, after: &Live, exits: &Exits) -> Live {
    let mut live = match statement {
        Statement::Assign { target, .. } => {
            let mut live = *after;
            live.remove(*target);
            live
        }

        Statement::If { .. } => after_operands(statement, after, exits),

        Statement::While { condition, body } => {
            let mut head = *after;
            condition.add_reads(&mut head);

            loop {
                let exits = Exits {
                    after_break: *after,
                    after_continue: head,
                    thrown: exits.thrown,
                };
                let grown = head | before_block(body, &head, &exits);

                if grown == head {
                    break head;
                }
                head = grown;
            }
        }

        Statement::Try { body, catch, .. } => {
            let handler = before_block(catch, after, exits);
            let inside = Exits {
                thrown: exits.thrown | handler,
                ..*exits
            };
            before_block(body, &(*after | handler), &inside) | handler
        }

        Statement::Break => exits.after_break,
        Statement::Continue => exits.after_continue,
        Statement::Return(_) | Statement::Throw(_) => Live::default(),
        Statement::Store { .. } | Statement::Evaluate(_) | Statement::Share(_) => *after,
    };

    for operand in statement.operands() {
        operand.add_reads(&mut live);
    }
    live | exits.thrown
}

/// What is live once the statement's own operands have been evaluated.
pub fn after_operands(statement: &Statement, after: &Live, exits: &Exits) -> Live {
    match statement {
        Statement::If {
            then, otherwise, ..
        } => before_block(then, after, exits) | before_block(otherwise, after, exits),
        Statement::Assign { target, .. } => {
            let mut live = *after;
            live.remove(*target);
            live
        }
        Statement::Return(_) | Statement::Throw(_) => exits.thrown,
        _ => *after,
    }
}
