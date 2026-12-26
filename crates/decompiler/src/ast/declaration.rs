use lifter::{Function, Variable};
use oxc::{allocator::ArenaVec, ast::ast::*, span::SPAN};

use super::Builder;
use crate::{Style, layout::initial_state, names};

impl<'a> Builder<'a> {
    /// Declarations that have no better place, the initial state if this is the program
    /// itself, the functions declared inside, then the code that uses them.
    pub(super) fn body(&self, function: &Function) -> ArenaVec<'a, Statement<'a>> {
        let state = if function.entry == self.root {
            initial_state(&function.body)
        } else {
            0
        };
        let (state, code) = function.body.split_at(state);

        let leading = self.leading(function);
        let mut sections = Vec::new();
        if function.functions.is_empty() {
            let code = leading.into_iter().chain(self.statements(code));
            return self.list(code);
        }

        sections.push(leading.into_iter().collect());
        sections.push(self.statements(state));
        sections.extend(
            function
                .functions
                .iter()
                .map(|inner| vec![self.function(inner)]),
        );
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
        let declarators = variables
            .iter()
            .map(|variable| self.declarator(*variable, None));

        (!variables.is_empty()).then(|| {
            let kind = VariableDeclarationKind::Let;
            let declarators = self.list(declarators);
            Statement::new_variable_declaration(SPAN, kind, declarators, false, &self.ast)
        })
    }

    pub(super) fn declarator(
        &self,
        variable: Variable,
        value: Option<Expression<'a>>,
    ) -> VariableDeclarator<'a> {
        VariableDeclarator::new(SPAN, self.binding(variable), None, value, false, &self.ast)
    }

    fn function(&self, function: &Function) -> Statement<'a> {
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
        let parameters = FormalParameters::boxed(
            SPAN,
            FormalParameterKind::FormalParameter,
            self.list(parameters),
            None,
            &self.ast,
        );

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
            parameters,
            None,
            Some(body),
            &self.ast,
        )
    }

    fn binding(&self, variable: Variable) -> BindingPattern<'a> {
        let name = self.text(&self.name(variable));
        BindingPattern::new_binding_identifier(SPAN, name, &self.ast)
    }
}
