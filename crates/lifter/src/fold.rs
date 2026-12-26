//! Moves a value into the one place that uses it, when nothing can tell the difference.
//!
//! A value may move past other code only if both orders give the same result. Constants
//! always may. Inert values may pass other inert ones. Anything else may only pass constants
//! and reads of variables it cannot assign.

use std::collections::BTreeSet;

use disassembler::Address;

use crate::{
    chain::Link,
    effects::Effects,
    liveness::{self, Exits, Live},
    tree::{Block, Expression, Function, Statement, Variable},
};

pub fn fold(function: &mut Function, captured: &BTreeSet<Variable>, effects: &Effects) {
    let folder = Folder {
        function: function.entry,
        captured,
        effects,
    };
    let body = std::mem::take(&mut function.body);
    function.body = folder.block(body, &Live::default(), &Exits::default());

    for inner in &mut function.functions {
        fold(inner, captured, effects);
    }
}

struct Folder<'a> {
    function: Address,
    captured: &'a BTreeSet<Variable>,
    effects: &'a Effects,
}

/// One step in evaluating a statement's operands.
#[derive(Clone, Copy, PartialEq)]
enum Step {
    Read(Variable),
    /// Looks at objects without changing them: a property read or an operator.
    Observe,
    /// May run arbitrary code.
    Act,
}

impl Folder<'_> {
    /// Only this function can see the variable, so only its own statements can change it.
    fn private(&self, variable: Variable) -> bool {
        variable.owner == self.function && !self.captured.contains(&variable)
    }

    fn block(&self, mut pending: Block, after: &Live, exits: &Exits) -> Block {
        let mut finished = Block::new();
        let mut live = *after;

        while let Some(mut statement) = pending.pop() {
            self.nested(&mut statement, &live, exits);

            let unread = liveness::after_operands(&statement, &live, exits);
            self.rejoin(&mut statement, &mut pending, &unread, &exits.thrown);
            while self.absorb(&mut statement, &mut pending, &unread, &exits.thrown) {}

            if let Some(statement) = self.prune(statement, &live) {
                live = liveness::before_statement(&statement, &live, exits);
                finished.push(statement);
            }
        }

        finished.reverse();
        finished
    }

    fn nested(&self, statement: &mut Statement, after: &Live, exits: &Exits) {
        match statement {
            Statement::If {
                then, otherwise, ..
            } => {
                for inner in [then, otherwise] {
                    *inner = self.block(std::mem::take(inner), after, exits);
                }
            }

            Statement::While { .. } => {
                let head = liveness::before_statement(statement, after, exits);
                let exits = Exits {
                    after_break: *after,
                    after_continue: head,
                    thrown: exits.thrown,
                };
                if let Statement::While { body, .. } = statement {
                    *body = self.block(std::mem::take(body), &head, &exits);
                }
            }

            Statement::Try { body, catch, .. } => {
                *catch = self.block(std::mem::take(catch), after, exits);

                let handler = liveness::before_block(catch, after, exits);
                let inside = Exits {
                    thrown: exits.thrown | handler,
                    ..*exits
                };
                *body = self.block(std::mem::take(body), &(*after | handler), &inside);
            }

            _ => {}
        }
    }

    /// Rejoins the condition the previous statement continues, if this one can do without the
    /// value it remembered.
    fn rejoin(&self, statement: &mut Statement, pending: &mut Block, unread: &Live, thrown: &Live) {
        let Some(link) = pending.last().and_then(Link::of) else {
            return;
        };
        let forgotten = !unread.contains(link.remembered) && !thrown.contains(link.remembered);

        if forgotten
            && self.private(link.remembered)
            && self.private(link.condition)
            && link.can_repeat_in(statement, self.effects)
        {
            link.repeat_in(statement);
            pending.pop();
            pending.push(link.joined());
        }
    }

    /// Pulls one earlier assignment into the statement; false when none can move.
    fn absorb(
        &self,
        statement: &mut Statement,
        pending: &mut Block,
        unread: &Live,
        thrown: &Live,
    ) -> bool {
        let steps = steps(statement);
        let read: Vec<Variable> = statement
            .operands()
            .into_iter()
            .flat_map(Expression::reads)
            .collect();

        for (position, step) in steps.iter().enumerate().rev() {
            let Step::Read(variable) = *step else {
                continue;
            };
            let used_once = read.iter().filter(|other| **other == variable).count() == 1;
            if !self.private(variable) || unread.contains(variable) || !used_once {
                continue;
            }

            let Some(source) = self.source(variable, pending, &steps[..position], thrown) else {
                continue;
            };
            let Statement::Assign { value, .. } = pending.remove(source) else {
                unreachable!("a source is an assignment");
            };

            let reads_before = steps[..position]
                .iter()
                .filter(|step| matches!(step, Step::Read(_)))
                .count();
            replace_nth_read(statement, reads_before, value);
            return true;
        }
        false
    }

    /// Where the variable gets the value it is read with, if that value may move to the read
    /// past the operands evaluated `earlier`.
    fn source(
        &self,
        variable: Variable,
        pending: &[Statement],
        earlier: &[Step],
        thrown: &Live,
    ) -> Option<usize> {
        let source = pending
            .iter()
            .rposition(|statement| statement.mentions(variable))?;
        let Statement::Assign { target, value } = &pending[source] else {
            return None;
        };

        let movable = *target == variable
            && (value.is_constant()
                || self.undisturbed(value, &pending[source + 1..], thrown)
                    && self.passes(value, earlier));
        movable.then_some(source)
    }

    /// Whether `value` may move past the statements that follow it. None of them may assign
    /// what a `catch` would see, since an error in `value` would now come after them.
    fn undisturbed(&self, value: &Expression, between: &[Statement], thrown: &Live) -> bool {
        let reads = value.reads();

        between.iter().all(|statement| match statement {
            Statement::Assign {
                target,
                value: passed,
            } => {
                (passed.is_constant() || passed.is_inert() && value.is_inert())
                    && self.private(*target)
                    && !reads.contains(target)
                    && !thrown.contains(*target)
            }
            _ => false,
        })
    }

    /// Whether `value` may be evaluated after the operands that come before its use.
    fn passes(&self, value: &Expression, earlier: &[Step]) -> bool {
        earlier.iter().all(|step| match step {
            Step::Read(variable) => {
                self.private(*variable) || !self.effects.may_assign(value, *variable)
            }
            Step::Observe => value.is_inert(),
            Step::Act => false,
        })
    }

    /// Drops an assignment nobody reads, keeping whatever its value does.
    fn prune(&self, statement: Statement, after: &Live) -> Option<Statement> {
        match statement {
            Statement::Assign { target, value }
                if self.private(target) && !after.contains(target) =>
            {
                (!value.is_constant()).then_some(Statement::Evaluate(value))
            }
            Statement::Evaluate(value) if is_idle(&value) => None,
            other => Some(other),
        }
    }
}

/// Whether evaluating the expression can neither do anything nor fail.
fn is_idle(expression: &Expression) -> bool {
    match expression {
        Expression::Variable(_) => true,
        Expression::Array(_) | Expression::Object(_) => {
            expression.children().into_iter().all(is_idle)
        }
        other => other.is_constant(),
    }
}

fn steps(statement: &Statement) -> Vec<Step> {
    let mut steps = Vec::new();
    for operand in statement.operands() {
        expression_steps(operand, &mut steps);
    }
    steps
}

/// The parts of `&&`, `||` and `?:` that may not run are left out: nothing moves into them.
fn expression_steps(expression: &Expression, steps: &mut Vec<Step>) {
    match expression {
        Expression::Variable(variable) => steps.push(Step::Read(*variable)),

        Expression::Logical { left: first, .. }
        | Expression::Conditional {
            condition: first, ..
        } => {
            expression_steps(first, steps);
            steps.push(if expression.is_inert() {
                Step::Observe
            } else {
                Step::Act
            });
        }

        constant if constant.is_constant() => {}

        other => {
            for child in other.children() {
                expression_steps(child, steps);
            }
            match other {
                Expression::Array(_) | Expression::Object(_) | Expression::Not(_) => {}
                Expression::Member { .. } | Expression::Binary { .. } => steps.push(Step::Observe),
                _ => steps.push(Step::Act),
            }
        }
    }
}

/// Replaces the read that comes after `skip` other reads, in the order `steps` lists them.
fn replace_nth_read(statement: &mut Statement, skip: usize, value: Expression) {
    let mut remaining = skip;
    let mut value = Some(value);

    for operand in statement.operands_mut() {
        replace_nth_in(operand, &mut remaining, &mut value);
    }
}

fn replace_nth_in(
    expression: &mut Expression,
    remaining: &mut usize,
    value: &mut Option<Expression>,
) {
    match expression {
        Expression::Variable(_) => {
            if *remaining == 0
                && let Some(value) = value.take()
            {
                *expression = value;
            }
            *remaining = remaining.wrapping_sub(1);
        }

        Expression::Logical { left: first, .. }
        | Expression::Conditional {
            condition: first, ..
        } => replace_nth_in(first, remaining, value),

        _ => {
            for child in expression.children_mut() {
                replace_nth_in(child, remaining, value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use disassembler::BinaryOp;

    use super::*;

    fn variable(register: u8) -> Variable {
        Variable { owner: 0, register }
    }

    fn read(register: u8) -> Expression {
        Expression::Variable(variable(register))
    }

    fn call(entry: Address) -> Expression {
        Expression::Invoke {
            entry,
            arguments: vec![],
        }
    }

    fn assign(register: u8, value: Expression) -> Statement {
        Statement::Assign {
            target: variable(register),
            value,
        }
    }

    fn sum(left: Expression, right: Expression) -> Expression {
        Expression::Binary {
            op: BinaryOp::Add,
            left: Box::new(left),
            right: Box::new(right),
        }
    }

    fn function(entry: Address, functions: Vec<Function>, body: Block) -> Function {
        Function {
            entry,
            parameters: vec![],
            functions,
            body,
        }
    }

    fn folded(body: Block) -> Block {
        let called = [10, 20].map(|entry| function(entry, vec![], vec![]));
        let mut function = function(0, called.into(), body);
        let effects = Effects::new(&function);
        fold(&mut function, &BTreeSet::new(), &effects);
        function.body
    }

    #[test]
    fn values_join_their_use_in_evaluation_order() {
        let body = vec![
            assign(1, call(10)),
            assign(2, call(20)),
            Statement::Return(sum(read(1), read(2))),
        ];

        assert_eq!(folded(body), [Statement::Return(sum(call(10), call(20)))]);
    }

    #[test]
    fn calls_are_never_reordered() {
        let body = vec![
            assign(2, call(20)),
            assign(1, call(10)),
            Statement::Return(sum(read(1), read(2))),
        ];

        assert_eq!(
            folded(body),
            [
                assign(2, call(20)),
                Statement::Return(sum(call(10), read(2)))
            ]
        );
    }

    #[test]
    fn a_value_read_twice_stays_in_its_variable() {
        let body = vec![
            assign(1, call(10)),
            Statement::Return(sum(read(1), read(1))),
        ];

        assert_eq!(folded(body.clone()), body);
    }

    #[test]
    fn a_value_still_needed_after_a_loop_iteration_is_kept() {
        let counter = assign(1, sum(read(1), read(2)));
        let body = vec![
            assign(2, call(10)),
            Statement::While {
                condition: Expression::Boolean(true),
                body: vec![counter],
            },
        ];

        assert_eq!(folded(body.clone()), body);
    }

    #[test]
    fn a_property_read_never_moves_past_a_call() {
        let member = Expression::Member {
            object: Box::new(Expression::Window),
            property: Box::new(Expression::Literal(disassembler::Literal::String(
                "x".into(),
            ))),
        };
        let body = vec![assign(1, member), Statement::Return(sum(call(10), read(1)))];

        assert_eq!(folded(body.clone()), body);
    }
}
