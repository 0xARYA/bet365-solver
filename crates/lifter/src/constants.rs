//! Replaces variables with their value where it is known at every use.

use std::collections::BTreeSet;

use disassembler::Literal;

use crate::tree::{Block, Expression, Function, Statement, Variable};

pub fn propagate_constants(function: &mut Function, captured: &BTreeSet<Variable>) {
    let mut assigned = Vec::new();
    collect_assigned(&function.body, &mut assigned);

    let private =
        |variable: &Variable| variable.owner == function.entry && !captured.contains(variable);
    let once: BTreeSet<Variable> = assigned
        .iter()
        .copied()
        .filter(|variable| private(variable) && !function.parameters.contains(variable))
        .filter(|variable| assigned.iter().filter(|other| *other == variable).count() == 1)
        .collect();

    let unchanging: BTreeSet<Variable> = function
        .parameters
        .iter()
        .copied()
        .filter(|parameter| private(parameter) && !assigned.contains(parameter))
        .chain(once.iter().copied())
        .collect();

    constants(&mut function.body, &once, &unchanging);
    defaults(&mut function.body, &private);
}

fn collect_assigned(block: &Block, assigned: &mut Vec<Variable>) {
    for statement in block {
        if let Statement::Assign { target, .. } = statement {
            assigned.push(*target);
        }
        for inner in statement.blocks() {
            collect_assigned(inner, assigned);
        }
    }
}

/// t = 4; ... t ... t   =>   ... 4 ... 4      when `t` is never assigned again
fn constants(block: &mut Block, once: &BTreeSet<Variable>, unchanging: &BTreeSet<Variable>) {
    for at in 0..block.len() {
        let (before, rest) = block.split_at_mut(at + 1);

        if let Statement::Assign { target, value } = &before[at]
            && once.contains(target)
            && spreads(value, rest, unchanging)
        {
            let known = Expression::Variable(*target);
            for statement in rest {
                replace(statement, &known, value);
            }
        }
        for inner in block[at].blocks_mut() {
            constants(inner, once, unchanging);
        }
    }
}

/// Whether the value reads as well as its variable at every use. A caught error cannot enter
/// another `catch`, where the same name means that one's error.
fn spreads(value: &Expression, rest: &[Statement], unchanging: &BTreeSet<Variable>) -> bool {
    fn catches(statement: &Statement) -> bool {
        matches!(statement, Statement::Try { .. })
            || statement.blocks().into_iter().flatten().any(catches)
    }

    match value {
        Expression::Literal(Literal::Number(_)) | Expression::Undefined => true,
        Expression::Variable(variable) => unchanging.contains(variable),
        Expression::Caught => !rest.iter().any(catches),
        _ => false,
    }
}

/// t = x || ""; f(t || "")   =>   t = x || ""; f(t)
fn defaults(block: &mut Block, private: &impl Fn(&Variable) -> bool) {
    for at in 0..block.len() {
        if let [Statement::Assign { target, value }, next, ..] = &mut block[at..]
            && private(target)
            && let Expression::Logical {
                and: false, right, ..
            } = value
            && right.is_constant()
        {
            let defaulted = Expression::Logical {
                and: false,
                left: Box::new(Expression::Variable(*target)),
                right: right.clone(),
            };
            for operand in next.operands_mut() {
                replace_in(operand, &defaulted, &Expression::Variable(*target));
            }
        }
        for inner in block[at].blocks_mut() {
            defaults(inner, private);
        }
    }
}

fn replace(statement: &mut Statement, known: &Expression, value: &Expression) {
    for expression in statement.expressions_mut() {
        replace_in(expression, known, value);
    }
    for inner in statement.blocks_mut().into_iter().flatten() {
        replace(inner, known, value);
    }
}

pub fn replace_in(expression: &mut Expression, known: &Expression, value: &Expression) {
    if expression == known {
        *expression = value.clone();
        return;
    }
    for child in expression.children_mut() {
        replace_in(child, known, value);
    }
}
