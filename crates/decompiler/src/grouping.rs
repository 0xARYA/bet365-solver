//! Decides where an empty line helps: around blocks, and where unrelated work begins.

use lifter::{Expression, Statement, Variable};

use crate::layout::Layout;

/// Whether a block is long enough for empty lines to help.
pub fn is_worth_grouping(block: &[Statement]) -> bool {
    block.len() > 3 || block.iter().any(is_block)
}

/// Whether to separate two neighbours, each either one statement or a counter and its loop.
pub fn separates(before: &[Statement], after: &[Statement], layout: &Layout) -> bool {
    let ([.., last], [first, ..], [.., end]) = (before, after, after) else {
        return false;
    };

    if is_block(last) {
        return true;
    }

    let starts_anew = is_block(end) || Kind::of(last, layout) != Kind::of(first, layout);
    starts_anew && !prepares(last, after)
}

/// Whether the statement sets up a value the following ones use.
fn prepares(statement: &Statement, following: &[Statement]) -> bool {
    let prepared = match statement {
        Statement::Assign { target, .. } => Some(*target),
        Statement::Store { object, .. } => owner(object),
        Statement::Evaluate(Expression::Method { object, .. }) => owner(object),
        _ => None,
    };
    prepared.is_some_and(|variable| following.iter().any(|next| next.mentions(variable)))
}

fn is_block(statement: &Statement) -> bool {
    matches!(
        statement,
        Statement::If { .. } | Statement::While { .. } | Statement::Try { .. }
    )
}

/// The variable at the start of `v.a.b`.
fn owner(expression: &Expression) -> Option<Variable> {
    match expression {
        Expression::Variable(variable) => Some(*variable),
        Expression::Member { object, .. } => owner(object),
        _ => None,
    }
}

#[derive(PartialEq)]
enum Kind {
    Declaration,
    /// Sets a property of the variable, as when filling in a new object.
    Property(Option<Variable>),
    Action,
}

impl Kind {
    fn of(statement: &Statement, layout: &Layout) -> Self {
        match statement {
            Statement::Store { object, .. } => Self::Property(owner(object)),
            _ if layout.declaration(statement).is_some() => Self::Declaration,
            _ => Self::Action,
        }
    }
}
