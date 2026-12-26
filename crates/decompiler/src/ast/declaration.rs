use lifter::{Function, Variable};
use oxc::{
    allocator::{ArenaBox, ArenaVec},
    ast::ast::*,
    span::SPAN,
};

use super::Builder;
use crate::{Style, layout::initial_state, names};

impl<'a> Builder<'a> {
    /// Declarations that have no better place, the initial state if this is the program
    /// itself, the functions declared inside, then the code that uses them.
    pub(super) fn body(&self, function: &Function) -> ArenaVec<'a, Statement<'a>> {
        let leading = self.leading(function);
        if function.functions.is_empty() {
            let code = self.statements(&function.body);
            return self.list(leading.into_iter().chain(code));
        }

        let state = if function.entry == self.root {
            initial_state(&function.body)
        } else {
            0
        };
        let (state, code) = function.body.split_at(state);

        let mut sections = vec![leading.into_iter().collect(), self.statements(state)];
        let functions = function.functions.iter();
        sections.extend(functions.map(|inner| vec![self.function(inner)]));
        sections.push(self.statements(code));

        let mut body = Vec::new();
        for section in sections.into_iter().filter(|section| !section.is_empty()) {
            if !body.is_empty() {
                body.push(self.gap());
            }
            body.extend(section);
        }
        self.list(body)
    }

    fn leading(&self, function: &Function) -> Option<Statement<'a>> {
        let variables = self.layout.leading(function.entry);
        if variables.is_empty() {
            return None;
        }

        let kind = VariableDeclarationKind::Let;
        let declarators = variables
            .iter()
            .map(|variable| self.declarator(*variable, None));
        let declarators = self.list(declarators);

        Some(Statement::new_variable_declaration(
            SPAN,
            kind,
            declarators,
            false,
            &self.ast,
        ))
    }

    pub(super) fn declarator(
        &self,
        variable: Variable,
        value: Option<Expression<'a>>,
    ) -> VariableDeclarator<'a> {
        VariableDeclarator::new(SPAN, self.binding(variable), None, value, false, &self.ast)
    }

    fn function(&self, function: &Function) -> Statement<'a> {
        let name = self.text(&names::function(function.entry));
        let body = FunctionBody::boxed(SPAN, self.list([]), self.body(function), &self.ast);

        Statement::new_function_declaration(
            SPAN,
            FunctionType::FunctionDeclaration,
            Some(BindingIdentifier::new(SPAN, name, &self.ast)),
            false,
            false,
            false,
            None,
            None,
            self.parameters(function),
            None,
            Some(body),
            &self.ast,
        )
    }

    fn parameters(&self, function: &Function) -> ArenaBox<'a, FormalParameters<'a>> {
        let parameters = match self.style {
            Style::Readable => function.parameters.as_slice(),
            Style::Runnable => &[],
        };
        let parameters = parameters.iter().map(|parameter| {
            let binding = self.binding(*parameter);
            FormalParameter::new(
                SPAN,
                self.list([]),
                binding,
                None,
                None,
                false,
                None,
                false,
                false,
                &self.ast,
            )
        });

        FormalParameters::boxed(
            SPAN,
            FormalParameterKind::FormalParameter,
            self.list(parameters),
            None,
            &self.ast,
        )
    }

    fn binding(&self, variable: Variable) -> BindingPattern<'a> {
        let name = self.text(&self.name(variable));
        BindingPattern::new_binding_identifier(SPAN, name, &self.ast)
    }
}
