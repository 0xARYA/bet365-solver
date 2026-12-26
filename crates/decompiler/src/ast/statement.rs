use disassembler::{BinaryOp, Literal};
use lifter::{Block, Expression, Statement as Lifted, Variable};
use oxc::{
    allocator::ArenaBox,
    ast::ast::{
        self, AssignmentTarget, BindingPattern, BlockStatement, CatchClause, CatchParameter,
        ForStatementInit, SimpleAssignmentTarget, Statement, VariableDeclarationKind,
    },
    span::SPAN,
    syntax::operator::{AssignmentOperator, UpdateOperator},
};

use super::{Builder, operator::compound};
use crate::{
    Style,
    grouping::{is_worth_grouping, separates},
    layout::{Declaration, assignments, counts},
    names,
};

impl<'a> Builder<'a> {
    /// A run of statements in groups, with each counter and its loop joined into a `for`.
    pub(super) fn statements(&self, statements: &[Lifted]) -> Vec<Statement<'a>> {
        let readable = self.style == Style::Readable;
        let grouped = readable && is_worth_grouping(statements);
        let mut built = Vec::new();
        let mut previous: &[Lifted] = &[];
        let mut rest = statements;

        while !rest.is_empty() {
            let (current, others) = rest.split_at(if self.starts_loop(rest) { 2 } else { 1 });

            if grouped && separates(previous, current, &self.layout) {
                built.push(self.gap());
            }
            built.push(match current {
                [initial, repeated] => self.counted(initial, repeated),
                single if readable => self.statement(&single[0]),
                single => self.guarded(&single[0]),
            });
            (previous, rest) = (current, others);
        }
        built
    }

    fn starts_loop(&self, statements: &[Lifted]) -> bool {
        let [initial, repeated, ..] = statements else {
            return false;
        };
        let declaration = self.layout.declaration(initial);

        self.style == Style::Readable
            && matches!(declaration, None | Some(Declaration::Counter))
            && counts(initial, repeated)
    }

    /// An empty statement, which `render` turns into an empty line.
    pub(super) fn gap(&self) -> Statement<'a> {
        Statement::new_empty_statement(SPAN, &self.ast)
    }

    pub(super) fn statement(&self, statement: &Lifted) -> Statement<'a> {
        match statement {
            Lifted::Assign {
                target,
                value: Expression::Invoke { entry, arguments },
            } if self.style == Style::Runnable => self.called(*target, *entry, arguments),

            Lifted::Assign { target, value } => match self.layout.declaration(statement) {
                Some(declaration) => self.declare(declaration, *target, value),
                None => {
                    let old = Expression::Variable(*target);
                    let assignment = self.assignment(self.target(*target), &old, value);
                    Statement::new_expression_statement(SPAN, assignment, &self.ast)
                }
            },

            Lifted::Store {
                object,
                property,
                value,
            } => {
                let old = Expression::Member {
                    object: Box::new(object.clone()),
                    property: Box::new(property.clone()),
                };
                let target = self.member(object, property).into();
                let assignment = self.assignment(target, &old, value);
                Statement::new_expression_statement(SPAN, assignment, &self.ast)
            }

            Lifted::Evaluate(value) => {
                Statement::new_expression_statement(SPAN, self.expression(value), &self.ast)
            }

            Lifted::If {
                condition,
                then,
                otherwise,
            } => Statement::new_if_statement(
                SPAN,
                self.expression(condition),
                self.braced(then),
                match otherwise.as_slice() {
                    [] => None,
                    [chained @ Lifted::If { .. }] => Some(self.statement(chained)),
                    _ => Some(self.braced(otherwise)),
                },
                &self.ast,
            ),

            Lifted::While { condition, body } => Statement::new_while_statement(
                SPAN,
                self.expression(condition),
                self.braced(body),
                &self.ast,
            ),

            Lifted::Break => Statement::new_break_statement(SPAN, None, &self.ast),
            Lifted::Continue => Statement::new_continue_statement(SPAN, None, &self.ast),

            Lifted::Try { body, catch, .. } if self.style == Style::Runnable => {
                self.guarded_try(body, catch)
            }

            Lifted::Try {
                body,
                catch,
                finally,
            } => {
                let parameter = catch.iter().any(uses_error).then(|| {
                    let name = names::CAUGHT;
                    let error = BindingPattern::new_binding_identifier(SPAN, name, &self.ast);
                    CatchParameter::new(SPAN, error, None, &self.ast)
                });
                let handler = CatchClause::boxed(SPAN, parameter, self.block(catch), &self.ast);

                Statement::new_try_statement(
                    SPAN,
                    self.block(body),
                    Some(handler),
                    (!finally.is_empty()).then(|| self.block(finally)),
                    &self.ast,
                )
            }

            Lifted::Share(registers) => self.share(registers),

            Lifted::Return(value) => {
                let value = (*value != Expression::Undefined).then(|| self.expression(value));
                Statement::new_return_statement(SPAN, value, &self.ast)
            }

            Lifted::Throw(value) => {
                Statement::new_throw_statement(SPAN, self.expression(value), &self.ast)
            }
        }
    }

    fn declare(
        &self,
        declaration: Declaration,
        variable: Variable,
        value: &Expression,
    ) -> Statement<'a> {
        let kind = match declaration {
            Declaration::Constant => VariableDeclarationKind::Const,
            Declaration::Variable | Declaration::Counter => VariableDeclarationKind::Let,
        };
        let value = (*value != Expression::Undefined).then(|| self.expression(value));
        let declarator = self.declarator(variable, value);
        Statement::new_variable_declaration(SPAN, kind, self.list([declarator]), false, &self.ast)
    }

    fn counted(&self, initial: &Lifted, repeated: &Lifted) -> Statement<'a> {
        let Lifted::Assign {
            target,
            value: start,
        } = initial
        else {
            unreachable!("a counter starts with an assignment");
        };
        let Lifted::While { condition, body } = repeated else {
            unreachable!("a counter is followed by its loop");
        };
        let Some((Lifted::Assign { value: step, .. }, body)) = body.split_last() else {
            unreachable!("a counted loop ends by stepping its counter");
        };

        let initial = if self.layout.declaration(initial).is_some() {
            let declarator = self.declarator(*target, Some(self.expression(start)));
            let kind = VariableDeclarationKind::Let;
            let declarators = self.list([declarator]);
            ForStatementInit::new_variable_declaration(SPAN, kind, declarators, false, &self.ast)
        } else {
            let old = Expression::Variable(*target);
            self.assignment(self.target(*target), &old, start).into()
        };

        let numeric = matches!(start, Expression::Literal(Literal::Number(_)))
            && body.iter().all(|inner| assignments(inner, *target) == 0);

        Statement::new_for_statement(
            SPAN,
            Some(initial),
            Some(self.expression(condition)),
            Some(self.step(*target, step, numeric)),
            self.braced(body),
            &self.ast,
        )
    }

    /// `i++` only equals `i += 1` for a counter known to hold a number.
    fn step(&self, counter: Variable, value: &Expression, numeric: bool) -> ast::Expression<'a> {
        let by_one = match value {
            Expression::Binary { op, right, .. }
                if numeric && **right == Expression::Literal(Literal::Number(1.0)) =>
            {
                match op {
                    BinaryOp::Add => Some(UpdateOperator::Increment),
                    BinaryOp::Subtract => Some(UpdateOperator::Decrement),
                    _ => None,
                }
            }
            _ => None,
        };
        let Some(operator) = by_one else {
            let old = Expression::Variable(counter);
            return self.assignment(self.target(counter), &old, value);
        };

        let name = self.text(&self.name(counter));
        let counter =
            SimpleAssignmentTarget::new_assignment_target_identifier(SPAN, name, &self.ast);
        ast::Expression::new_update_expression(SPAN, operator, false, counter, &self.ast)
    }

    /// `target = value`, or `target += ...` when the value starts from the old one.
    fn assignment(
        &self,
        target: AssignmentTarget<'a>,
        old: &Expression,
        value: &Expression,
    ) -> ast::Expression<'a> {
        let (operator, value) = match value {
            Expression::Binary { op, left, right } if **left == *old && old.is_inert() => {
                match compound(*op) {
                    Some(operator) => (operator, right.as_ref()),
                    None => (AssignmentOperator::Assign, value),
                }
            }
            _ => (AssignmentOperator::Assign, value),
        };
        let value = self.expression(value);

        ast::Expression::new_assignment_expression(SPAN, operator, target, value, &self.ast)
    }

    fn target(&self, variable: Variable) -> AssignmentTarget<'a> {
        if self.style == Style::Runnable {
            return self.register(variable).into();
        }
        let name = self.text(&self.name(variable));
        AssignmentTarget::new_assignment_target_identifier(SPAN, name, &self.ast)
    }

    fn block(&self, block: &Block) -> ArenaBox<'a, BlockStatement<'a>> {
        BlockStatement::boxed(SPAN, self.list(self.statements(block)), &self.ast)
    }

    fn braced(&self, block: &[Lifted]) -> Statement<'a> {
        Statement::new_block_statement(SPAN, self.list(self.statements(block)), &self.ast)
    }
}

/// Whether a statement of a `catch` block reads the error that block received.
fn uses_error(statement: &Lifted) -> bool {
    let nested = match statement {
        Lifted::Try { body, finally, .. } => vec![body, finally],
        other => other.blocks().into_vec(),
    };
    let reads_it = |expression: &Expression| expression.any(&|part| *part == Expression::Caught);

    statement.expressions().into_iter().any(reads_it)
        || nested.into_iter().flatten().any(uses_error)
}
