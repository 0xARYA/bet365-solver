//! Trades a long `if` at the end of a function for an early `return`.

use super::expressions::opposite;
use crate::tree::{Block, Expression, Statement};

/// f() { ... if (c) { long } }   =>   f() { ... if (!c) { return } long }
pub fn guard(body: &mut Block) {
    let Some(Statement::If {
        condition,
        then,
        otherwise,
    }) = body.last()
    else {
        return;
    };
    if !otherwise.is_empty() || size(then) < WORTH_GUARDING {
        return;
    }
    let Some(condition) = opposite_of(condition) else {
        return;
    };

    let Some(Statement::If { then, .. }) = body.pop() else {
        unreachable!("checked above");
    };
    body.push(Statement::If {
        condition,
        then: vec![Statement::Return(Expression::Undefined)],
        otherwise: Block::new(),
    });
    body.extend(then);
}

/// How many statements a block needs before losing its indentation pays for a `return`.
const WORTH_GUARDING: usize = 4;

fn size(block: &Block) -> usize {
    let nested = |statement: &Statement| statement.blocks().into_iter().map(size).sum::<usize>();
    block.iter().map(|statement| 1 + nested(statement)).sum()
}

/// The negated condition, if it is as easy to read as the condition itself.
fn opposite_of(condition: &Expression) -> Option<Expression> {
    match condition {
        Expression::Not(inner) => Some((**inner).clone()),
        Expression::Variable(_) | Expression::Member { .. } => {
            Some(Expression::Not(Box::new(condition.clone())))
        }
        Expression::Binary { op, left, right } => Some(Expression::Binary {
            op: opposite(*op)?,
            left: left.clone(),
            right: right.clone(),
        }),
        Expression::Logical { and, left, right } => Some(Expression::Logical {
            and: !and,
            left: Box::new(opposite_of(left)?),
            right: Box::new(opposite_of(right)?),
        }),
        _ => None,
    }
}
