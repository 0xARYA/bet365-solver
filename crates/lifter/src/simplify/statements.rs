//! Joins and reshapes whole statements.

use super::{
    expressions::{rewrite, truthiness},
    take,
};
use crate::tree::{Block, Expression, Statement, Variable};

pub fn block(block: &mut Block) {
    for statement in block.iter_mut() {
        for inner in statement.blocks_mut() {
            self::block(inner);
        }

        *statement = restate(std::mem::replace(statement, Statement::Break));
        for expression in statement.expressions_mut() {
            rewrite(expression);
        }
    }

    *block = std::mem::take(block)
        .into_iter()
        .flat_map(unnest)
        .fold(Block::new(), join);
}

/// Adds a statement to a block, merging it with the last one where they were one before.
fn join(mut block: Block, statement: Statement) -> Block {
    match (block.last_mut(), statement) {
        // t = x; t = t || y   =>   t = x || y
        (
            Some(Statement::Assign { target, value }),
            Statement::Assign {
                target: again,
                value: Expression::Logical { and, left, right },
            },
        ) if *target == again && *left == Expression::Variable(again) && right.is_constant() => {
            *value = Expression::Logical {
                and,
                left: Box::new(take(value)),
                right,
            };
        }

        // if (a) { return 1 } if (b) { return 1 }   =>   if (a || b) { return 1 }
        (
            Some(Statement::If {
                condition,
                then,
                otherwise,
            }),
            Statement::If {
                condition: alternative,
                then: same,
                otherwise: rest,
            },
        ) if *then == same
            && matches!(same.as_slice(), [only] if leaves(only))
            && otherwise.is_empty() =>
        {
            *condition = Expression::Logical {
                and: false,
                left: Box::new(take(condition)),
                right: Box::new(alternative),
            };
            *otherwise = rest;
        }

        (_, statement) => block.push(statement),
    }
    block
}

/// if (c) { return } else { ... }   =>   if (c) { return } ...
/// if (c) { x } else { x }          =>   x
fn unnest(statement: Statement) -> Block {
    match statement {
        Statement::If {
            condition,
            then,
            otherwise,
        } if condition.is_inert() && then == otherwise => then,

        Statement::If {
            condition: Expression::Boolean(true),
            then,
            ..
        } => then,

        Statement::If {
            condition,
            then,
            otherwise,
        } if then.last().is_some_and(leaves) => {
            let guard = Statement::If {
                condition,
                then,
                otherwise: Block::new(),
            };
            std::iter::once(guard).chain(otherwise).collect()
        }
        other => vec![other],
    }
}

fn leaves(statement: &Statement) -> bool {
    matches!(
        statement,
        Statement::Return(_) | Statement::Throw(_) | Statement::Break | Statement::Continue
    )
}

fn restate(statement: Statement) -> Statement {
    match statement {
        Statement::If {
            condition,
            then,
            otherwise,
        } => restate_if(condition, then, otherwise),

        // a && f()   =>   if (a) { f() }      a || f()   =>   if (!a) { f() }
        Statement::Evaluate(Expression::Logical { and, left, right }) => Statement::If {
            condition: if and {
                *left
            } else {
                truthiness(Expression::Not(left))
            },
            then: vec![Statement::Evaluate(*right)],
            otherwise: Block::new(),
        },

        // while (true) { if (c) break; ... }   =>   while (!c) { ... }
        Statement::While {
            condition: Expression::Boolean(true),
            mut body,
        } if leaves_first(&body) => {
            let Statement::If { condition, .. } = body.remove(0) else {
                unreachable!("checked by leaves_first");
            };
            Statement::While {
                condition: truthiness(Expression::Not(Box::new(condition))),
                body,
            }
        }

        other => other,
    }
}

fn restate_if(condition: Expression, mut then: Block, mut otherwise: Block) -> Statement {
    match (then.as_mut_slice(), otherwise.as_mut_slice()) {
        // if (c) { t = x } else { t = y }   =>   t = c ? x : y
        (
            [Statement::Assign { target, value }],
            [
                Statement::Assign {
                    target: other,
                    value: alternative,
                },
            ],
        ) if target == other => Statement::Assign {
            target: *target,
            value: Expression::Conditional {
                condition: Box::new(condition),
                then: Box::new(take(value)),
                otherwise: Box::new(take(alternative)),
            },
        },

        // if (t) { t = x }   =>   t = t && x      if (!t) { t = x }   =>   t = t || x
        ([Statement::Assign { target, value }], [])
            if let Some(and) = short_circuit(&condition, *target) =>
        {
            Statement::Assign {
                target: *target,
                value: Expression::Logical {
                    and,
                    left: Box::new(Expression::Variable(*target)),
                    right: Box::new(take(value)),
                },
            }
        }

        // if (a) { if (b) { ... } }   =>   if (a && b) { ... }
        (
            [
                Statement::If {
                    condition: inner,
                    then: body,
                    otherwise: rest,
                },
            ],
            [],
        ) if rest.is_empty() => Statement::If {
            condition: Expression::Logical {
                and: true,
                left: Box::new(truthiness(condition)),
                right: Box::new(take(inner)),
            },
            then: std::mem::take(body),
            otherwise,
        },

        // if (a) { x } else if (b) { x }   =>   if (a || b) { x }
        (
            same,
            [
                Statement::If {
                    condition: alternative,
                    then: repeated,
                    otherwise: rest,
                },
            ],
        ) if *same == **repeated => Statement::If {
            condition: Expression::Logical {
                and: false,
                left: Box::new(truthiness(condition)),
                right: Box::new(take(alternative)),
            },
            otherwise: std::mem::take(rest),
            then,
        },

        // if (c) {} else { ... }   =>   if (!c) { ... }
        ([], [_, ..]) => Statement::If {
            condition: truthiness(Expression::Not(Box::new(condition))),
            then: otherwise,
            otherwise: then,
        },

        _ => Statement::If {
            condition: truthiness(condition),
            then,
            otherwise,
        },
    }
}

/// `Some(true)` when the condition tests the variable itself, `Some(false)` when its
/// negation.
fn short_circuit(condition: &Expression, variable: Variable) -> Option<bool> {
    let value = Expression::Variable(variable);
    match condition {
        Expression::Not(inner) if **inner == value => Some(false),
        direct if *direct == value => Some(true),
        _ => None,
    }
}

fn leaves_first(body: &Block) -> bool {
    matches!(
        body.first(),
        Some(Statement::If { then, otherwise, .. })
            if then.as_slice() == [Statement::Break] && otherwise.is_empty()
    )
}
