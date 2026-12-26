//! Code that works on the registers themselves and carries on after an error, using the
//! helpers in `runtime.js`.

use disassembler::{Address, Register};
use lifter::{Block, Expression, Statement as Lifted, Variable};
use oxc::{
    ast::ast::{
        self, BindingPattern, BlockStatement, CatchClause, CatchParameter, MemberExpression,
        Statement, VariableDeclarationKind, VariableDeclarator,
    },
    span::SPAN,
};

use super::Builder;
use crate::names;

const OUTER: &str = "outer";

impl<'a> Builder<'a> {
    /// `try { statement } catch (error) { discard(error); }`
    pub(super) fn guarded(&self, statement: &Lifted) -> Statement<'a> {
        let built = self.statement(statement);
        if !can_fail(statement) {
            return built;
        }

        let discard = self.run("discard", [self.identifier(names::CAUGHT)]);
        self.catching(vec![built], vec![self.evaluate(discard)], None)
    }

    /// A `try` of the program's own, inside which errors are not discarded.
    pub(super) fn guarded_try(&self, body: &Block, catch: &Block) -> Statement<'a> {
        let name = BindingPattern::new_binding_identifier(SPAN, OUTER, &self.ast);
        let entered = self.run("enterTry", []);
        let declarator = VariableDeclarator::new(SPAN, name, None, Some(entered), false, &self.ast);
        let enter = Statement::new_variable_declaration(
            SPAN,
            VariableDeclarationKind::Const,
            self.list([declarator]),
            false,
            &self.ast,
        );

        let mut handler = vec![self.evaluate(self.run("enterCatch", []))];
        handler.extend(self.statements(catch));

        let leave = self.evaluate(self.run("leaveTry", [self.identifier(OUTER)]));
        let attempt = self.catching(self.statements(body), handler, Some(vec![leave]));
        Statement::new_block_statement(SPAN, self.list([enter, attempt]), &self.ast)
    }

    /// `r[register]`
    pub(super) fn register(&self, variable: Variable) -> MemberExpression<'a> {
        MemberExpression::new_computed_member_expression(
            SPAN,
            self.identifier("r"),
            self.number(variable.register.into()),
            false,
            &self.ast,
        )
    }

    /// `called(into, callee, [parameters], ...arguments);`
    pub(super) fn called(
        &self,
        into: Variable,
        entry: Address,
        arguments: &[Expression],
    ) -> Statement<'a> {
        let into = self.number(into.register.into());
        let arguments = arguments.iter().map(|argument| self.expression(argument));
        let passed = [into]
            .into_iter()
            .chain(self.entered(entry))
            .chain(arguments);
        self.evaluate(self.run("called", passed))
    }

    /// `detached(callee, [parameters])`, a new function every time like the closures of the
    /// interpreter.
    pub(super) fn detached(&self, entry: Address) -> ast::Expression<'a> {
        self.run("detached", self.entered(entry))
    }

    /// `share(...registers);`
    pub(super) fn share(&self, registers: &[Register]) -> Statement<'a> {
        let numbers = registers
            .iter()
            .map(|register| self.number((*register).into()));
        self.evaluate(self.run("share", numbers))
    }

    fn entered(&self, entry: Address) -> [ast::Expression<'a>; 2] {
        let numbers = self.signatures[&entry]
            .iter()
            .map(|parameter| self.number(parameter.register.into()).into());
        let parameters = ast::Expression::new_array_expression(SPAN, self.list(numbers), &self.ast);

        [self.identifier(&names::function(entry)), parameters]
    }

    fn run(
        &self,
        helper: &str,
        arguments: impl IntoIterator<Item = ast::Expression<'a>>,
    ) -> ast::Expression<'a> {
        ast::Expression::new_call_expression(
            SPAN,
            self.identifier(helper),
            None,
            self.list(arguments.into_iter().map(Into::into)),
            false,
            &self.ast,
        )
    }

    fn catching(
        &self,
        body: Vec<Statement<'a>>,
        handler: Vec<Statement<'a>>,
        finally: Option<Vec<Statement<'a>>>,
    ) -> Statement<'a> {
        let block = |statements| BlockStatement::boxed(SPAN, self.list(statements), &self.ast);
        let error = BindingPattern::new_binding_identifier(SPAN, names::CAUGHT, &self.ast);
        let parameter = CatchParameter::new(SPAN, error, None, &self.ast);
        let clause = CatchClause::boxed(SPAN, Some(parameter), block(handler), &self.ast);

        Statement::new_try_statement(
            SPAN,
            block(body),
            Some(clause),
            finally.map(block),
            &self.ast,
        )
    }

    fn evaluate(&self, expression: ast::Expression<'a>) -> Statement<'a> {
        Statement::new_expression_statement(SPAN, expression, &self.ast)
    }
}

/// Whether the statement itself can raise an error to discard. Nested blocks and called
/// functions guard their own statements, and conditions only read a register.
fn can_fail(statement: &Lifted) -> bool {
    match statement {
        Lifted::Assign { value, .. } | Lifted::Evaluate(value) => {
            !(value.is_constant()
                || matches!(value, Expression::Variable(_) | Expression::Invoke { .. }))
        }
        Lifted::Store { .. } => true,
        _ => false,
    }
}
