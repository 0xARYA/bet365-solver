//! Rewrites register instructions as statements over variables, one instruction each.

use std::collections::{BTreeMap, BTreeSet};

use analyzer::{Analysis, LostResults, Outcome};
use anyhow::{Context, Result, bail, ensure};
use disassembler::{Address, Instruction, Literal, Program, Register};
use extractor::{Preset, Registers};

use crate::{
    control_flow::{self, Structure},
    guarded,
    scope::Scopes,
    tree::{Block, Expression, Function, Statement, Variable},
};

pub struct Lifted {
    pub program: Function,
    /// Variables used by a function other than their owner.
    pub captured: BTreeSet<Variable>,
}

/// `on_registers` is for code that works on the registers themselves: it keeps what each
/// return shares, and leaves it to the runtime to apply.
pub fn lift(
    program: &Program,
    structure: &Structure,
    registers: &Registers,
    on_registers: bool,
) -> Result<Lifted> {
    let analysis = Analysis::new(program, registers)?;

    let mut lifter = Lifter {
        scopes: Scopes::new(program, &analysis)?,
        program,
        lost_results: analysis.lost_results()?,
        registers,
        on_registers,
        bodies: structure
            .functions
            .iter()
            .map(|function| (function.entry, &function.body))
            .collect(),
        captured: BTreeSet::new(),
        guarded: guarded::functions(structure),
    };

    let mut program = lifter.function(lifter.scopes.root())?;
    if program.body.last() == Some(&EXIT) {
        program.body.pop();
    }

    Ok(Lifted {
        program,
        captured: lifter.captured,
    })
}

/// How the end of the program is written until it is known to be the last statement.
const EXIT: Statement = Statement::Return(Expression::Undefined);

struct Lifter<'a> {
    scopes: Scopes<'a>,
    program: &'a Program,
    lost_results: LostResults,
    registers: &'a Registers,
    on_registers: bool,
    bodies: BTreeMap<Address, &'a control_flow::Block>,
    captured: BTreeSet<Variable>,
    /// Functions whose errors may reach a caller's `catch`.
    guarded: BTreeSet<Address>,
}

impl Lifter<'_> {
    fn function(&mut self, entry: Address) -> Result<Function> {
        let body = self
            .block(entry, self.bodies[&entry], false)
            .with_context(|| format!("in function {entry:#x}"))?;

        let parameters = self.scopes.parameters(entry)?;
        let parameters = parameters
            .iter()
            .map(|register| self.variable(entry, *register))
            .collect::<Result<_>>()?;

        let functions = self
            .scopes
            .children(entry)
            .into_iter()
            .map(|child| self.function(child))
            .collect::<Result<_>>()?;

        Ok(Function {
            entry,
            parameters,
            functions,
            body,
        })
    }

    fn block(
        &mut self,
        function: Address,
        block: &control_flow::Block,
        in_try: bool,
    ) -> Result<Block> {
        let mut lifted = Block::new();
        for statement in block {
            if let control_flow::Statement::Instruction(_, Instruction::Return { shared, .. }) =
                statement
                && self.on_registers
                && !shared.is_empty()
            {
                lifted.push(Statement::Share(shared.to_vec()));
            }
            lifted.push(self.statement(function, statement, in_try)?);
        }
        Ok(lifted)
    }

    fn statement(
        &mut self,
        function: Address,
        statement: &control_flow::Statement,
        in_try: bool,
    ) -> Result<Statement> {
        use control_flow::Statement as Flow;

        Ok(match statement {
            Flow::Instruction(_, Instruction::Throw { value }) if !in_try => {
                self.discarded_throw(function, *value)?
            }
            Flow::Instruction(address, instruction) if self.loses_result(*address)? => {
                self.unassigned_call(function, instruction)?
            }
            Flow::Instruction(_, instruction) => self.instruction(function, instruction)?,

            Flow::If {
                condition,
                negated,
                then,
                otherwise,
                ..
            } => {
                let condition = self.value(function, *condition)?;
                Statement::If {
                    condition: if *negated {
                        Expression::Not(Box::new(condition))
                    } else {
                        condition
                    },
                    then: self.block(function, then, in_try)?,
                    otherwise: self.block(function, otherwise, in_try)?,
                }
            }

            Flow::Loop { body, .. } => Statement::While {
                condition: Expression::Boolean(true),
                body: self.block(function, body, in_try)?,
            },

            Flow::Break => Statement::Break,
            Flow::Continue => Statement::Continue,

            Flow::Try {
                error,
                body,
                catch,
                finally,
                ..
            } => {
                let receive = Statement::Assign {
                    target: self.variable(function, *error)?,
                    value: Expression::Caught,
                };
                let mut handler = vec![receive];
                handler.extend(self.block(function, catch, false)?);

                Statement::Try {
                    body: self.block(function, body, true)?,
                    catch: handler,
                    finally: self.block(function, finally, false)?,
                }
            }
        })
    }

    /// Outside a `try` a throw has no effect beyond evaluating its value.
    fn discarded_throw(&mut self, function: Address, value: Register) -> Result<Statement> {
        ensure!(
            !self.guarded.contains(&function),
            "a throw is caught or discarded depending on the caller"
        );
        Ok(Statement::Evaluate(self.value(function, value)?))
    }

    /// Whether the interpreter overwrites the result of the call.
    fn loses_result(&self, address: Address) -> Result<bool> {
        if self.on_registers {
            return Ok(false);
        }

        let index = self.program.index_of(address);
        let index = index.context("statement outside the program")?;

        let outcome = self.lost_results.outcome(index);
        ensure!(
            outcome != Outcome::Uncertain,
            "the call at {address:#x} loses its result only on some paths"
        );
        Ok(outcome == Outcome::Lost)
    }

    fn unassigned_call(
        &mut self,
        function: Address,
        instruction: &Instruction,
    ) -> Result<Statement> {
        let Statement::Assign { target, value } = self.instruction(function, instruction)? else {
            bail!("only calls lose their result, not {instruction}");
        };
        if let Expression::Invoke { entry, .. } = value {
            ensure!(
                self.scopes.variable(entry, target.register)? == target,
                "{entry:#x} overwrites r{} of its caller {function:#x}",
                target.register
            );
        }
        Ok(Statement::Evaluate(value))
    }

    fn instruction(&mut self, function: Address, instruction: &Instruction) -> Result<Statement> {
        let mut values = Vec::new();
        for register in instruction.read() {
            values.push(self.value(function, register)?);
        }
        let mut values = values.into_iter();
        let mut next = || Box::new(values.next().expect("one value per register read"));

        let value = match instruction {
            Instruction::Load { value, .. } => Expression::Literal(value.clone()),
            Instruction::Move { .. } => *next(),
            Instruction::Eval { .. } => Expression::Eval(next()),
            Instruction::Array { .. } => Expression::Array(values.collect()),

            Instruction::Get { .. } => Expression::Member {
                object: next(),
                property: next(),
            },

            Instruction::Binary { op, .. } => Expression::Binary {
                op: *op,
                left: next(),
                right: next(),
            },

            Instruction::Call { .. } => Expression::Call {
                function: next(),
                this: next(),
                arguments: values.collect(),
            },

            Instruction::New { .. } => Expression::New {
                constructor: next(),
                arguments: values.collect(),
            },

            Instruction::Closure { entry, .. } => Expression::Function(*entry),

            Instruction::CallVm {
                entry, arguments, ..
            } => {
                let bound: Vec<Expression> = values.collect();
                let passed = self.scopes.parameters(*entry)?.iter().map(|parameter| {
                    let position = arguments.iter().position(|b| b.parameter == *parameter);
                    position.map_or(Expression::Undefined, |position| bound[position].clone())
                });
                Expression::Invoke {
                    entry: *entry,
                    arguments: passed.collect(),
                }
            }

            Instruction::Set { .. } => {
                return Ok(Statement::Store {
                    object: *next(),
                    property: *next(),
                    value: *next(),
                });
            }

            Instruction::Return { .. } => return Ok(Statement::Return(*next())),
            Instruction::Throw { .. } => return Ok(Statement::Throw(*next())),
            Instruction::Exit => return Ok(EXIT),

            Instruction::Jump { .. }
            | Instruction::Branch { .. }
            | Instruction::Try { .. }
            | Instruction::EndRegion => bail!("control flow left in a block: {instruction}"),
        };

        let into = instruction.written().expect("value instructions assign");
        Ok(Statement::Assign {
            target: self.variable(function, into)?,
            value,
        })
    }

    fn value(&mut self, function: Address, register: Register) -> Result<Expression> {
        let registers = self.registers;

        Ok(match registers.presets.get(&register) {
            Some(Preset::Number(number)) => {
                Expression::Literal(Literal::Number(f64::from(*number)))
            }
            Some(Preset::Undefined) => Expression::Undefined,
            None if register == registers.window => Expression::Window,
            None if register == registers.this => Expression::This,
            None => Expression::Variable(self.variable(function, register)?),
        })
    }

    fn variable(&mut self, function: Address, register: Register) -> Result<Variable> {
        let registers = self.registers;
        let reserved = registers.presets.contains_key(&register)
            || [registers.ip, registers.this, registers.window].contains(&register);
        ensure!(
            !reserved,
            "r{register} is reserved by the interpreter but used as a variable"
        );

        let variable = self.scopes.variable(function, register)?;
        if variable.owner != function {
            self.captured.insert(variable);
        }
        Ok(variable)
    }
}
