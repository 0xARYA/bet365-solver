use std::collections::BTreeMap;

use anyhow::Result;
use oxc::{
    ast::ast::*,
    ast_visit::{Visit, walk},
    syntax::operator::UnaryOperator,
};

use crate::{
    only,
    syntax::{Interpreter, byte, identifier, number},
};

#[derive(Debug, Clone, PartialEq)]
pub struct Registers {
    pub ip: u8,
    /// Holds `this` inside closures and the global object at the top level.
    pub this: u8,
    /// Bound to `window` by the call that starts the program.
    pub window: u8,
    pub presets: BTreeMap<u8, Preset>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Preset {
    Number(i32),
    Undefined,
}

pub fn read(program: &Program, vm: &Interpreter) -> Result<Registers> {
    let mut reader = Reader {
        vm,
        this: Vec::new(),
        window: Vec::new(),
        presets: BTreeMap::new(),
    };
    reader.visit_program(program);

    Ok(Registers {
        ip: vm.ip,
        this: only("this register", &reader.this)?,
        window: only("window register", &reader.window)?,
        presets: reader.presets,
    })
}

struct Reader<'v> {
    vm: &'v Interpreter,
    this: Vec<u8>,
    window: Vec<u8>,
    presets: BTreeMap<u8, Preset>,
}

impl Reader<'_> {
    /// Matches `registers[n]` for a literal `n`.
    fn register(&self, member: &ComputedMemberExpression) -> Option<u8> {
        let on_registers = identifier(&member.object)? == self.vm.registers;
        let register = byte(number(&member.expression)?).ok()?;

        on_registers.then_some(register)
    }

    fn record_initial_value(&mut self, register: u8, value: &Expression) {
        match value.get_inner_expression() {
            Expression::NumericLiteral(literal) => {
                self.presets
                    .insert(register, Preset::Number(literal.value as i32));
            }
            Expression::UnaryExpression(unary) if unary.operator == UnaryOperator::Void => {
                self.presets.insert(register, Preset::Undefined);
            }
            // `registers[this] = window`, written through a local.
            Expression::Identifier(_) => self.this.push(register),
            _ => {}
        }
    }
}

/// Matches the call that starts the program: `vm(payload, register, window)`.
fn entry_window_register(call: &CallExpression) -> Option<u8> {
    let [_, register, value] = call.arguments.as_slice() else {
        return None;
    };
    let binds_window = identifier(value.as_expression()?) == Some("window");

    binds_window
        .then(|| byte(number(register.as_expression()?)?).ok())
        .flatten()
}

impl<'a> Visit<'a> for Reader<'_> {
    fn visit_assignment_expression(&mut self, assignment: &AssignmentExpression<'a>) {
        if let AssignmentTarget::ComputedMemberExpression(target) = &assignment.left
            && let Some(register) = self.register(target)
            && register != self.vm.ip
        {
            self.record_initial_value(register, &assignment.right);
        }

        walk::walk_assignment_expression(self, assignment);
    }

    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        self.window.extend(entry_window_register(call));

        walk::walk_call_expression(self, call);
    }
}
