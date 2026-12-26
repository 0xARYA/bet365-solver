//! Rewrites statement shapes the compiler produced into the source forms they came from.
//!
//! Every rewrite is exact, with two exceptions that assume page code has no side effects: a
//! method call evaluates its receiver once where the bytecode evaluates it twice, and that
//! receiver may be a `new Date()`.

mod expressions;
mod guard;
mod statements;

use std::collections::BTreeSet;

use crate::{
    arrange,
    constants::propagate_constants,
    tree::{Expression, Function, Statement, Variable},
};

pub fn simplify(function: &mut Function, captured: &BTreeSet<Variable>) {
    statements::block(&mut function.body);
    propagate_constants(function, captured);
    arrange::arrange(function, captured);
    guard::guard(&mut function.body);

    // Falling off the end already returns undefined.
    if function.body.last() == Some(&Statement::Return(Expression::Undefined)) {
        function.body.pop();
    }

    for inner in &mut function.functions {
        simplify(inner, captured);
    }
}

fn take(expression: &mut Expression) -> Expression {
    std::mem::replace(expression, Expression::Undefined)
}
