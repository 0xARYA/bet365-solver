use disassembler::Literal;
use lifter::Expression as Lifted;
use oxc::{
    allocator::ArenaVec,
    ast::ast::{
        Argument, Expression, IdentifierName, MemberExpression, ObjectPropertyKind, PropertyKey,
        RegExp, RegExpFlags, RegExpPattern,
    },
    span::SPAN,
    syntax::operator::{LogicalOperator, UnaryOperator},
};

use super::{Builder, operator::binary};
use crate::{Style, names};

impl<'a> Builder<'a> {
    pub(super) fn expression(&self, expression: &Lifted) -> Expression<'a> {
        match expression {
            Lifted::Variable(variable) if self.style == Style::Runnable => {
                self.register(*variable).into()
            }
            Lifted::Variable(variable) => self.identifier(&self.name(*variable)),
            Lifted::Literal(Literal::String(text)) => {
                Expression::new_string_literal(SPAN, self.text(text), None, &self.ast)
            }
            Lifted::Literal(Literal::Number(number)) => self.number(*number),
            Lifted::Boolean(value) => Expression::new_boolean_literal(SPAN, *value, &self.ast),
            Lifted::Undefined => self.identifier("undefined"),
            Lifted::This if self.style == Style::Runnable => self.identifier("receiver"),
            Lifted::This => Expression::new_this_expression(SPAN, &self.ast),
            Lifted::Window => self.identifier("window"),
            Lifted::Caught => self.identifier(names::CAUGHT),
            Lifted::Function(entry) if self.style == Style::Runnable => self.detached(*entry),
            Lifted::Function(entry) => self.identifier(&names::function(*entry)),

            Lifted::Array(items) => {
                let elements = items.iter().map(|item| self.expression(item).into());
                Expression::new_array_expression(SPAN, self.list(elements), &self.ast)
            }

            Lifted::Object(properties) => self.object(properties),

            Lifted::Member { object, property } => match global(object, property) {
                Some(name) => self.identifier(name),
                None => self.member(object, property).into(),
            },

            Lifted::Binary { op, left, right } => Expression::new_binary_expression(
                SPAN,
                self.expression(left),
                binary(*op),
                self.expression(right),
                &self.ast,
            ),

            Lifted::Not(inner) => Expression::new_unary_expression(
                SPAN,
                UnaryOperator::LogicalNot,
                self.expression(inner),
                &self.ast,
            ),

            Lifted::Logical { and, left, right } => Expression::new_logical_expression(
                SPAN,
                self.expression(left),
                if *and {
                    LogicalOperator::And
                } else {
                    LogicalOperator::Or
                },
                self.expression(right),
                &self.ast,
            ),

            Lifted::Conditional {
                condition,
                then,
                otherwise,
            } => Expression::new_conditional_expression(
                SPAN,
                self.expression(condition),
                self.expression(then),
                self.expression(otherwise),
                &self.ast,
            ),

            // `f.call(undefined, x)` and `f(x)` pass the same `this`.
            Lifted::Call {
                function,
                this,
                arguments,
            } if **this == Lifted::Undefined && matches!(**function, Lifted::Variable(_)) => {
                self.call(self.expression(function), arguments)
            }

            Lifted::Call {
                function,
                this,
                arguments,
            } => {
                let call = Expression::new_static_member_expression(
                    SPAN,
                    self.expression(function),
                    self.property("call"),
                    false,
                    &self.ast,
                );
                self.call(call, std::iter::once(this.as_ref()).chain(arguments))
            }

            Lifted::Method {
                object,
                property,
                arguments,
            } => match global(object, property) {
                Some(name) => self.call(self.identifier(name), arguments),
                None => self.call(self.member(object, property).into(), arguments),
            },

            Lifted::New {
                constructor,
                arguments,
            } if let Some((pattern, flags)) = regular_expression(constructor, arguments) => {
                self.regular_expression(&pattern, flags)
            }

            Lifted::New {
                constructor,
                arguments,
            } => Expression::new_new_expression(
                SPAN,
                self.expression(constructor),
                None,
                self.arguments(arguments),
                &self.ast,
            ),

            Lifted::Invoke { entry, arguments } => {
                self.call(self.identifier(&names::function(*entry)), arguments)
            }

            Lifted::Eval(code) => self.call(self.identifier("eval"), [code.as_ref()]),
        }
    }

    /// `object.name` when the property is a literal identifier, `object[property]` otherwise.
    pub(super) fn member(&self, object: &Lifted, property: &Lifted) -> MemberExpression<'a> {
        let object = self.expression(object);

        match static_name(property) {
            Some(name) => MemberExpression::new_static_member_expression(
                SPAN,
                object,
                self.property(name),
                false,
                &self.ast,
            ),
            None => MemberExpression::new_computed_member_expression(
                SPAN,
                object,
                self.expression(property),
                false,
                &self.ast,
            ),
        }
    }

    pub(super) fn call<'e>(
        &self,
        callee: Expression<'a>,
        arguments: impl IntoIterator<Item = &'e Lifted>,
    ) -> Expression<'a> {
        Expression::new_call_expression(
            SPAN,
            callee,
            None,
            self.arguments(arguments),
            false,
            &self.ast,
        )
    }

    fn arguments<'e>(
        &self,
        arguments: impl IntoIterator<Item = &'e Lifted>,
    ) -> ArenaVec<'a, Argument<'a>> {
        self.list(
            arguments
                .into_iter()
                .map(|argument| self.expression(argument).into()),
        )
    }

    fn object(&self, properties: &[(String, Lifted)]) -> Expression<'a> {
        let properties = properties.iter().map(|(name, value)| {
            let key = if is_identifier(name) {
                PropertyKey::new_static_identifier(SPAN, self.text(name), &self.ast)
            } else {
                PropertyKey::new_string_literal(SPAN, self.text(name), None, &self.ast)
            };
            let value = self.expression(value);
            ObjectPropertyKind::new_object_property(SPAN, key, value, false, &self.ast)
        });
        Expression::new_object_expression(SPAN, self.list(properties), &self.ast)
    }

    fn regular_expression(&self, pattern: &str, flags: RegExpFlags) -> Expression<'a> {
        let regex = RegExp {
            pattern: RegExpPattern {
                text: self.text(pattern).into(),
                pattern: None,
            },
            flags,
        };
        Expression::new_reg_exp_literal(SPAN, regex, None, &self.ast)
    }

    /// Number literals are never negative in JavaScript syntax; the sign is an operator.
    pub(super) fn number(&self, number: f64) -> Expression<'a> {
        let magnitude = match number.abs() {
            magnitude if magnitude.is_nan() => self.identifier("NaN"),
            magnitude if magnitude.is_infinite() => self.identifier("Infinity"),
            magnitude => Expression::new_numeric_literal(SPAN, magnitude, None, &self.ast),
        };

        if number.is_sign_negative() && !number.is_nan() {
            let negation = UnaryOperator::UnaryNegation;
            Expression::new_unary_expression(SPAN, negation, magnitude, &self.ast)
        } else {
            magnitude
        }
    }

    pub(super) fn identifier(&self, name: &str) -> Expression<'a> {
        Expression::new_identifier(SPAN, self.text(name), &self.ast)
    }

    fn property(&self, name: &str) -> IdentifierName<'a> {
        IdentifierName::new(SPAN, self.text(name), &self.ast)
    }
}

/// The property name, when it can be written after a dot.
fn static_name(property: &Lifted) -> Option<&str> {
    let Lifted::Literal(Literal::String(name)) = property else {
        return None;
    };
    is_identifier(name).then_some(name)
}

fn is_identifier(name: &str) -> bool {
    let mut characters = name.chars();
    let starts = characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_' || first == '$');

    starts && characters.all(|rest| rest.is_ascii_alphanumeric() || rest == '_' || rest == '$')
}

/// The name of `window.name` when it can stand on its own.
fn global<'e>(object: &Lifted, property: &'e Lifted) -> Option<&'e str> {
    static_name(property).filter(|name| *object == Lifted::Window && names::GLOBALS.contains(name))
}

/// The pattern and flags of `new RegExp("...", "...")`, if a `/.../` literal can hold them.
fn regular_expression(constructor: &Lifted, arguments: &[Lifted]) -> Option<(String, RegExpFlags)> {
    if !constructor.is_built_in(&["RegExp"]) {
        return None;
    }
    let (pattern, flags) = match arguments {
        [Lifted::Literal(Literal::String(pattern))] => (pattern, ""),
        [
            Lifted::Literal(Literal::String(pattern)),
            Lifted::Literal(Literal::String(flags)),
        ] => (pattern, flags.as_str()),
        _ => return None,
    };
    if pattern.is_empty() || pattern.contains(['/', '\n', '\r']) {
        return None;
    }

    let flags = flags
        .chars()
        .map(|flag| RegExpFlags::try_from(flag).ok())
        .collect::<Option<Vec<_>>>()?;
    let flags = flags
        .into_iter()
        .fold(RegExpFlags::empty(), |all, flag| all | flag);

    Some((pattern.clone(), flags))
}
