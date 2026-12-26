//! Rewrites single expressions, each rule matching one shape.

use disassembler::{BinaryOp, Literal};

use crate::tree::Expression;

/// Applied in this order, so later rules see what earlier ones produced.
const RULES: [fn(&Expression) -> Option<Expression>; 8] = [
    empty_literal,
    closure_comparison,
    true_conjunct_right,
    negated_comparison,
    literal_equality,
    true_conjunct_left,
    arithmetic,
    method_call,
];

pub fn rewrite(expression: &mut Expression) {
    for child in expression.children_mut() {
        rewrite(child);
    }
    for rule in RULES {
        if let Some(simpler) = rule(expression) {
            *expression = simpler;
        }
    }
}

/// new Object()   =>   {}      new Array()   =>   []
fn empty_literal(expression: &Expression) -> Option<Expression> {
    let Expression::New {
        constructor,
        arguments,
    } = expression
    else {
        return None;
    };
    if !arguments.is_empty() {
        return None;
    }
    if constructor.is_built_in(&["Object"]) {
        return Some(Expression::Object(vec![]));
    }
    constructor
        .is_built_in(&["Array"])
        .then(|| Expression::Array(vec![]))
}

/// x !== function () {}   =>   true: a closure is a new object every time it is created
fn closure_comparison(expression: &Expression) -> Option<Expression> {
    let Expression::Binary {
        op: op @ (BinaryOp::StrictEqual | BinaryOp::StrictNotEqual),
        left,
        right,
    } = expression
    else {
        return None;
    };
    (left.is_inert() && matches!(**right, Expression::Function(_)))
        .then(|| Expression::Boolean(*op == BinaryOp::StrictNotEqual))
}

/// x && true   =>   x, where only truthiness matters to a boolean x
fn true_conjunct_right(expression: &Expression) -> Option<Expression> {
    let Expression::Logical {
        and: true,
        left,
        right,
    } = expression
    else {
        return None;
    };
    (is_boolean(left) && **right == Expression::Boolean(true)).then(|| (**left).clone())
}

/// true && x   =>   x
fn true_conjunct_left(expression: &Expression) -> Option<Expression> {
    let Expression::Logical {
        and: true,
        left,
        right,
    } = expression
    else {
        return None;
    };
    (**left == Expression::Boolean(true)).then(|| (**right).clone())
}

/// (a > b) == 0   =>   !(a > b)
fn negated_comparison(expression: &Expression) -> Option<Expression> {
    let Expression::Binary {
        op: BinaryOp::Equal,
        left,
        right,
    } = expression
    else {
        return None;
    };
    (is_boolean(left) && **right == Expression::Literal(Literal::Number(0.0)))
        .then(|| truthiness(Expression::Not(left.clone())))
}

/// 0 == 0   =>   true
fn literal_equality(expression: &Expression) -> Option<Expression> {
    let (BinaryOp::Equal, left, right) = numbers(expression)? else {
        return None;
    };
    Some(Expression::Boolean(left == right))
}

/// Folds adding, subtracting or multiplying two number literals. Shifts are left alone,
/// since `1 << 7` says more than `128`.
fn arithmetic(expression: &Expression) -> Option<Expression> {
    let (op, left, right) = numbers(expression)?;
    let result = match op {
        BinaryOp::Add => left + right,
        BinaryOp::Subtract => left - right,
        BinaryOp::Multiply => left * right,
        _ => return None,
    };
    Some(Expression::Literal(Literal::Number(result)))
}

/// object[property].call(object, ...)   =>   object[property](...)
fn method_call(expression: &Expression) -> Option<Expression> {
    let Expression::Call {
        function,
        this,
        arguments,
    } = expression
    else {
        return None;
    };
    let Expression::Member { object, property } = function.as_ref() else {
        return None;
    };
    (object == this && (object.is_inert() || is_new_date(object))).then(|| Expression::Method {
        object: object.clone(),
        property: property.clone(),
        arguments: arguments.clone(),
    })
}

/// The operator and operands of an operation on two number literals.
fn numbers(expression: &Expression) -> Option<(BinaryOp, f64, f64)> {
    let Expression::Binary { op, left, right } = expression else {
        return None;
    };
    let (Expression::Literal(Literal::Number(left)), Expression::Literal(Literal::Number(right))) =
        (left.as_ref(), right.as_ref())
    else {
        return None;
    };
    Some((*op, *left, *right))
}

/// Two of these made in a row are interchangeable, short of the clock ticking in between.
fn is_new_date(expression: &Expression) -> bool {
    matches!(
        expression,
        Expression::New { constructor, arguments }
            if arguments.is_empty() && constructor.is_built_in(&["Date"])
    )
}

/// Whether the value can only be `true` or `false`.
fn is_boolean(expression: &Expression) -> bool {
    match expression {
        Expression::Boolean(_) | Expression::Not(_) => true,
        Expression::Binary { op, .. } => matches!(
            op,
            BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::StrictEqual
                | BinaryOp::StrictNotEqual
                | BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual
        ),
        _ => false,
    }
}

/// An equivalent expression where only truthiness matters, with negations pushed inwards.
pub fn truthiness(condition: Expression) -> Expression {
    let Expression::Not(inner) = condition else {
        return condition;
    };

    match *inner {
        Expression::Not(positive) => truthiness(*positive),
        Expression::Binary { op, left, right } if let Some(op) = opposite(op) => {
            Expression::Binary { op, left, right }
        }
        other => Expression::Not(Box::new(other)),
    }
}

/// Only equality has an exact opposite: `!(a < b)` differs from `a >= b` when either is NaN.
pub fn opposite(op: BinaryOp) -> Option<BinaryOp> {
    match op {
        BinaryOp::Equal => Some(BinaryOp::NotEqual),
        BinaryOp::NotEqual => Some(BinaryOp::Equal),
        BinaryOp::StrictEqual => Some(BinaryOp::StrictNotEqual),
        BinaryOp::StrictNotEqual => Some(BinaryOp::StrictEqual),
        _ => None,
    }
}
