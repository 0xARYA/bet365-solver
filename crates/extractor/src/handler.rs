//! Symbolic evaluation of one opcode handler.
//!
//! Operands fetched from the instruction stream stay symbolic, so the result describes what
//! the handler does with them without running it.

use std::collections::HashMap;

use anyhow::{Context, Result, bail, ensure};
use oxc::{
    ast::ast::*,
    ast_visit::{Visit, walk},
    syntax::operator::{AssignmentOperator, BinaryOperator, LogicalOperator},
};

use crate::{
    operand::{self, Operand},
    syntax::{Interpreter, block, identifier},
};

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// The n-th operand the handler fetched.
    Operand(usize),
    Register(Box<Value>),
    Number(f64),
    Member(Box<Value>, Box<Value>),
    Binary(BinaryOperator, Box<Value>, Box<Value>),
    Call(Box<Value>, Vec<Value>),
    Eval(Box<Value>),
    Constructed,
    Function,
    Registers,
    Bytecode,
    Unknown,
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    WriteRegister {
        register: Value,
        value: Value,
    },
    WriteMember {
        object: Value,
        key: Value,
        value: Value,
    },
    Jump {
        target: Value,
    },
    Branch {
        condition: Value,
        when: bool,
        target: Value,
    },
    Throw {
        value: Value,
    },
    Try {
        catch: Value,
        finally: Value,
    },
    BuildSet,
}

#[derive(Debug, Default)]
pub struct Behaviour {
    pub operands: Vec<Operand>,
    pub effects: Vec<Effect>,
}

pub fn observe(vm: &Interpreter, handler: &Function) -> Result<Behaviour> {
    let body = handler.body.as_ref().context("handler has no body")?;
    let mut evaluator = Evaluator {
        vm,
        scope: HashMap::new(),
        behaviour: Behaviour::default(),
    };

    evaluator.statements(&body.statements)?;
    Ok(evaluator.behaviour)
}

struct Evaluator<'v> {
    vm: &'v Interpreter,
    scope: HashMap<String, Value>,
    behaviour: Behaviour,
}

impl Evaluator<'_> {
    fn statements(&mut self, statements: &[Statement]) -> Result<()> {
        statements
            .iter()
            .try_for_each(|statement| self.statement(statement))
    }

    fn statement(&mut self, statement: &Statement) -> Result<()> {
        match statement {
            Statement::ExpressionStatement(statement) => {
                self.expression(&statement.expression)?;
            }
            Statement::VariableDeclaration(declaration) => self.declare(declaration)?,
            Statement::ThrowStatement(statement) => {
                let value = self.expression(&statement.argument)?;
                self.behaviour.effects.push(Effect::Throw { value });
            }
            Statement::TryStatement(statement) => self.try_regions(statement)?,
            // Loops only copy registers between frames; the operands and the remaining
            // effects already identify the handlers that contain them.
            Statement::ForStatement(_) => {}
            _ => bail!("unexpected statement in handler"),
        }
        Ok(())
    }

    fn declare(&mut self, declaration: &VariableDeclaration) -> Result<()> {
        for declarator in &declaration.declarations {
            let (Some(name), Some(init)) = (declarator.id.get_identifier_name(), &declarator.init)
            else {
                continue;
            };

            let value = self.expression(init)?;
            self.scope.insert(name.to_string(), value);
        }
        Ok(())
    }

    fn try_regions(&mut self, statement: &TryStatement) -> Result<()> {
        let handler = statement.handler.as_ref().context("try without catch")?;
        let finalizer = statement
            .finalizer
            .as_ref()
            .context("try without finally")?;

        let catch = self.region_start(&handler.body)?;
        let finally = self.region_start(finalizer)?;
        self.behaviour.effects.push(Effect::Try { catch, finally });
        Ok(())
    }

    /// The operand a block passes to the interpreter's "run from this address" helper.
    fn region_start(&self, block: &BlockStatement) -> Result<Value> {
        let mut calls = OperandCalls {
            scope: &self.scope,
            operands: Vec::new(),
        };
        calls.visit_block_statement(block);

        match calls.operands.as_slice() {
            [start] => Ok(start.clone()),
            found => bail!("expected one region start, found {found:?}"),
        }
    }

    fn fetch(&mut self, operand: Operand) -> Value {
        self.behaviour.operands.push(operand);
        Value::Operand(self.behaviour.operands.len() - 1)
    }

    fn expression(&mut self, expression: &Expression) -> Result<Value> {
        let expression = expression.get_inner_expression();

        if self.vm.reads_big_endian(expression, 4) {
            return Ok(self.fetch(Operand::Int32));
        }
        if self.vm.reads_byte(expression) {
            return Ok(self.fetch(Operand::Byte));
        }

        Ok(match expression {
            Expression::Identifier(identifier) => self.lookup(&identifier.name),
            Expression::NumericLiteral(literal) => Value::Number(literal.value),
            Expression::FunctionExpression(_) => Value::Function,
            Expression::ComputedMemberExpression(member) => {
                let object = self.expression(&member.object)?;
                let key = self.expression(&member.expression)?;
                member_of(object, key)
            }
            Expression::StaticMemberExpression(member) => {
                member_of(self.expression(&member.object)?, Value::Unknown)
            }
            Expression::BinaryExpression(binary) => Value::Binary(
                binary.operator,
                Box::new(self.expression(&binary.left)?),
                Box::new(self.expression(&binary.right)?),
            ),
            Expression::SequenceExpression(sequence) => self.sequence(&sequence.expressions)?,
            Expression::AssignmentExpression(assignment) => self.assignment(assignment)?,
            Expression::LogicalExpression(logical) => self.conditional_jump(logical)?,
            Expression::NewExpression(new) => self.construction(new)?,
            Expression::CallExpression(call) => self.call(call)?,
            _ => Value::Unknown,
        })
    }

    fn lookup(&self, name: &str) -> Value {
        if name == self.vm.registers {
            Value::Registers
        } else if name == self.vm.bytecode {
            Value::Bytecode
        } else {
            self.scope.get(name).cloned().unwrap_or(Value::Unknown)
        }
    }

    fn sequence(&mut self, expressions: &[Expression]) -> Result<Value> {
        let mut last = Value::Unknown;
        for expression in expressions {
            last = self.expression(expression)?;
        }
        Ok(last)
    }

    fn assignment(&mut self, assignment: &AssignmentExpression) -> Result<Value> {
        ensure!(
            assignment.operator == AssignmentOperator::Assign,
            "compound assignment"
        );
        let value = self.expression(&assignment.right)?;

        match &assignment.left {
            AssignmentTarget::AssignmentTargetIdentifier(target) => {
                self.scope.insert(target.name.to_string(), value.clone());
            }
            AssignmentTarget::ComputedMemberExpression(target) => {
                let object = self.expression(&target.object)?;
                let key = self.expression(&target.expression)?;
                let effect = self.store(object, key, value.clone());
                self.behaviour.effects.push(effect);
            }
            _ => bail!("unsupported assignment target"),
        }
        Ok(value)
    }

    fn store(&self, object: Value, key: Value, value: Value) -> Effect {
        let ip = Value::Number(f64::from(self.vm.ip));

        match object {
            Value::Registers if key == ip => Effect::Jump { target: value },
            Value::Registers => Effect::WriteRegister {
                register: key,
                value,
            },
            object => Effect::WriteMember { object, key, value },
        }
    }

    /// Turns `condition && (ip = target)` and `condition || (ip = target)` into a branch.
    fn conditional_jump(&mut self, logical: &LogicalExpression) -> Result<Value> {
        let condition = self.expression(&logical.left)?;
        let effects_before = self.behaviour.effects.len();
        self.expression(&logical.right)?;

        let jumps = matches!(
            self.behaviour.effects.get(effects_before),
            Some(Effect::Jump { .. })
        );
        if jumps && let Some(Effect::Jump { target }) = self.behaviour.effects.pop() {
            let when = logical.operator == LogicalOperator::And;
            self.behaviour.effects.push(Effect::Branch {
                condition,
                when,
                target,
            });
        }
        Ok(Value::Unknown)
    }

    fn construction(&mut self, new: &NewExpression) -> Result<Value> {
        if identifier(&new.callee) == Some("Set") {
            self.behaviour.effects.push(Effect::BuildSet);
        }

        self.expression(&new.callee)?;
        self.arguments(&new.arguments)?;
        Ok(Value::Constructed)
    }

    fn call(&mut self, call: &CallExpression) -> Result<Value> {
        let arguments = self.arguments(&call.arguments)?;

        Ok(match call.callee.get_inner_expression() {
            Expression::ArrowFunctionExpression(reader) if arguments.is_empty() => {
                let operand = operand::of_reader(self.vm, block(&reader.body)?)?;
                self.fetch(operand)
            }
            Expression::ArrowFunctionExpression(arrow) => self.inline(arrow, arguments)?,
            callee if identifier(callee) == Some("eval") => {
                let [code] = arguments
                    .try_into()
                    .ok()
                    .context("eval takes one argument")?;
                Value::Eval(Box::new(code))
            }
            callee => Value::Call(Box::new(self.expression(callee)?), arguments),
        })
    }

    fn inline(&mut self, arrow: &ArrowFunctionExpression, arguments: Vec<Value>) -> Result<Value> {
        for (parameter, argument) in arrow.params.items.iter().zip(arguments) {
            let name = parameter
                .pattern
                .get_identifier_name()
                .context("complex parameter")?;
            self.scope.insert(name.to_string(), argument);
        }

        self.statements(&block(&arrow.body)?.statements)?;
        Ok(Value::Unknown)
    }

    fn arguments(&mut self, arguments: &[Argument]) -> Result<Vec<Value>> {
        arguments
            .iter()
            .map(|argument| match argument.as_expression() {
                Some(expression) => self.expression(expression),
                None => Ok(Value::Unknown),
            })
            .collect()
    }
}

fn member_of(object: Value, key: Value) -> Value {
    match object {
        Value::Registers => Value::Register(Box::new(key)),
        object => Value::Member(Box::new(object), Box::new(key)),
    }
}

/// Collects the fetched operands that a block passes on as a sole call argument.
struct OperandCalls<'s> {
    scope: &'s HashMap<String, Value>,
    operands: Vec<Value>,
}

impl<'a> Visit<'a> for OperandCalls<'_> {
    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        if let [argument] = call.arguments.as_slice()
            && let Some(name) = argument.as_expression().and_then(identifier)
            && let Some(operand @ Value::Operand(_)) = self.scope.get(name)
        {
            self.operands.push(operand.clone());
        }

        walk::walk_call_expression(self, call);
    }
}
