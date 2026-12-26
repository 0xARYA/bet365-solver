use anyhow::{Result, bail};
use oxc::{
    ast::ast::*,
    ast_visit::{Visit, walk},
    syntax::operator::BinaryOperator,
};

use crate::syntax::{Interpreter, byte, identifier, number};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Operand {
    Byte,
    Int32,
    Double,
    String {
        key: u8,
    },
    /// Count-prefixed register numbers.
    Registers,
    /// Count-prefixed register numbers, each replaced by the register's value.
    Values,
}

const DOUBLE_EXPONENT_BIAS: f64 = 1023.0;

/// Identifies the operand decoded by one of the handlers' inline reader functions.
pub fn of_reader(vm: &Interpreter, body: &FunctionBody) -> Result<Operand> {
    let mut traits = ReaderTraits {
        vm,
        xor_key: None,
        length_prefix: false,
        unbiases_exponent: false,
        reads_registers: false,
        bytes_read: 0,
    };
    traits.visit_function_body(body);

    Ok(match traits {
        ReaderTraits {
            xor_key: Some(key),
            length_prefix: true,
            bytes_read: 3,
            ..
        } => Operand::String { key: byte(key)? },
        ReaderTraits {
            unbiases_exponent: true,
            bytes_read: 1,
            ..
        } => Operand::Double,
        ReaderTraits {
            reads_registers: true,
            bytes_read: 2,
            ..
        } => Operand::Values,
        ReaderTraits {
            reads_registers: false,
            bytes_read: 2,
            xor_key: None,
            ..
        } => Operand::Registers,
        _ => bail!("unrecognised operand reader"),
    })
}

struct ReaderTraits<'v> {
    vm: &'v Interpreter,
    xor_key: Option<f64>,
    length_prefix: bool,
    unbiases_exponent: bool,
    reads_registers: bool,
    bytes_read: usize,
}

impl ReaderTraits<'_> {
    fn xor_key(&self, binary: &BinaryExpression) -> Option<f64> {
        let vm = self.vm;
        if binary.operator != BinaryOperator::BitwiseXOR {
            return None;
        }

        if vm.reads_byte(&binary.right) {
            number(&binary.left)
        } else {
            number(&binary.right)
        }
    }
}

impl<'a> Visit<'a> for ReaderTraits<'_> {
    fn visit_expression(&mut self, expression: &Expression<'a>) {
        let vm = self.vm;

        if vm.reads_byte(expression) {
            self.bytes_read += 1;
            return;
        }

        self.length_prefix |= vm.reads_big_endian(expression, 2);
        match expression {
            Expression::BinaryExpression(binary) => {
                self.xor_key = self.xor_key.or(self.xor_key(binary));
            }
            Expression::NumericLiteral(literal) => {
                self.unbiases_exponent |= literal.value == DOUBLE_EXPONENT_BIAS;
            }
            Expression::ComputedMemberExpression(member) => {
                self.reads_registers |= identifier(&member.object) == Some(&vm.registers);
            }
            _ => {}
        }

        walk::walk_expression(self, expression);
    }
}
