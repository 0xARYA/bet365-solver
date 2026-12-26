//! Matchers for the source shapes the interpreter is built from.

use anyhow::{Context, Result, ensure};
use oxc::{
    ast::ast::*,
    syntax::operator::{BinaryOperator, UpdateOperator},
};

/// The identifiers and register through which the interpreter reads its instruction stream.
pub struct Interpreter {
    pub registers: String,
    pub bytecode: String,
    pub ip: u8,
}

pub struct Fetch<'a> {
    pub bytecode: &'a str,
    pub registers: &'a str,
    pub ip: f64,
}

pub struct HandlerEntry<'x, 'a> {
    pub table: &'x str,
    pub opcode: f64,
    pub function: &'x Function<'a>,
}

pub fn identifier<'x>(expression: &'x Expression) -> Option<&'x str> {
    match expression.get_inner_expression() {
        Expression::Identifier(identifier) => Some(identifier.name.as_str()),
        _ => None,
    }
}

pub fn number(expression: &Expression) -> Option<f64> {
    match expression.get_inner_expression() {
        Expression::NumericLiteral(literal) => Some(literal.value),
        _ => None,
    }
}

pub fn byte(value: f64) -> Result<u8> {
    ensure!(
        value.fract() == 0.0 && (0.0..256.0).contains(&value),
        "{value} is not a byte"
    );
    Ok(value as u8)
}

pub fn block<'x, 'a>(body: &'x ArrowFunctionBody<'a>) -> Result<&'x FunctionBody<'a>> {
    match body {
        ArrowFunctionBody::FunctionBody(body) => Ok(body),
        _ => None.context("arrow function has no block body"),
    }
}

/// Matches `bytecode[registers[ip]++]`.
pub fn fetch<'x>(expression: &'x Expression) -> Option<Fetch<'x>> {
    let Expression::ComputedMemberExpression(read) = expression.get_inner_expression() else {
        return None;
    };
    let Expression::UpdateExpression(update) = read.expression.get_inner_expression() else {
        return None;
    };
    let SimpleAssignmentTarget::ComputedMemberExpression(slot) = &update.argument else {
        return None;
    };
    let post_increment = !update.prefix && update.operator == UpdateOperator::Increment;

    post_increment.then_some(Fetch {
        bytecode: identifier(&read.object)?,
        registers: identifier(&slot.object)?,
        ip: number(&slot.expression)?,
    })
}

/// Matches `table[opcode] = function () { .. }`.
pub fn handler_entry<'x, 'a>(
    assignment: &'x AssignmentExpression<'a>,
) -> Option<HandlerEntry<'x, 'a>> {
    let AssignmentTarget::ComputedMemberExpression(slot) = &assignment.left else {
        return None;
    };
    let Expression::FunctionExpression(function) = &assignment.right else {
        return None;
    };

    function.params.items.is_empty().then_some(HandlerEntry {
        table: identifier(&slot.object)?,
        opcode: number(&slot.expression)?,
        function,
    })
}

impl Interpreter {
    pub fn reads_byte(&self, expression: &Expression) -> bool {
        fetch(expression).is_some_and(|fetch| {
            fetch.bytecode == self.bytecode
                && fetch.registers == self.registers
                && fetch.ip == f64::from(self.ip)
        })
    }

    /// Matches `byte << 24 | byte << 16 | ..` over `width` fetched bytes.
    pub fn reads_big_endian(&self, expression: &Expression, width: usize) -> bool {
        let mut terms = Vec::new();
        collect_or_terms(expression, &mut terms);

        terms.len() == width
            && terms
                .iter()
                .enumerate()
                .all(|(index, term)| self.reads_shifted_byte(term, 8 * (width - 1 - index)))
    }

    fn reads_shifted_byte(&self, term: &Expression, shift: usize) -> bool {
        match term {
            Expression::BinaryExpression(binary) if shift > 0 => {
                binary.operator == BinaryOperator::ShiftLeft
                    && number(&binary.right) == Some(shift as f64)
                    && self.reads_byte(&binary.left)
            }
            term => shift == 0 && self.reads_byte(term),
        }
    }
}

fn collect_or_terms<'x, 'a>(expression: &'x Expression<'a>, terms: &mut Vec<&'x Expression<'a>>) {
    match expression.get_inner_expression() {
        Expression::BinaryExpression(binary) if binary.operator == BinaryOperator::BitwiseOR => {
            collect_or_terms(&binary.left, terms);
            collect_or_terms(&binary.right, terms);
        }
        term => terms.push(term),
    }
}
