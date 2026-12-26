//! Rejoins conditions that were split up to remember a value on the way:
//!
//! ```text
//! a = x != undefined;
//! if (a) { t = x.y; a = t != undefined }      =>   a = x != undefined && x.y != undefined
//! if (a && t.z) ...                                if (a && x.y.z) ...
//! ```

use crate::{
    constants::replace_in,
    effects::Effects,
    tree::{Expression, Statement, Variable},
};

pub struct Link {
    /// The variable that holds the condition so far.
    pub condition: Variable,
    /// Whether the chain goes on while the condition holds (`&&`) or until it does (`||`).
    and: bool,
    /// The variable that remembers a value, and the value.
    pub remembered: Variable,
    value: Expression,
    rest: Expression,
}

impl Link {
    pub fn of(statement: &Statement) -> Option<Self> {
        let Statement::If {
            condition,
            then,
            otherwise,
        } = statement
        else {
            return None;
        };
        let (and, tested) = match condition {
            Expression::Not(inner) => (false, inner.as_ref()),
            direct => (true, direct),
        };
        let Expression::Variable(condition) = tested else {
            return None;
        };
        let [
            Statement::Assign {
                target: remembered,
                value,
            },
            Statement::Assign {
                target,
                value: rest,
            },
        ] = then.as_slice()
        else {
            return None;
        };

        let is_link = target == condition
            && remembered != condition
            && otherwise.is_empty()
            && value.is_inert()
            && !value.reads_variable(*condition)
            && !value.reads_variable(*remembered)
            && !rest.reads_variable(*condition);

        is_link.then(|| Self {
            condition: *condition,
            and,
            remembered: *remembered,
            value: value.clone(),
            rest: rest.clone(),
        })
    }

    /// Whether the statement can compute the remembered value again instead.
    pub fn can_repeat_in(&self, statement: &Statement, effects: &Effects) -> bool {
        let operands = statement.operands();

        effects.is_pure(&self.rest)
            && operands.iter().all(|operand| effects.is_pure(operand))
            && operands.iter().all(|operand| self.guards(operand))
    }

    /// Whether the expression reads the remembered value only when the link was followed.
    fn guards(&self, expression: &Expression) -> bool {
        match expression {
            Expression::Variable(variable) => *variable != self.remembered,

            Expression::Logical { and, left, right } => {
                let followed = *and == self.and && self.leads(left);
                self.guards(left) && (followed || self.guards(right))
            }

            Expression::Conditional {
                condition,
                then,
                otherwise,
            } if self.and && self.leads(condition) => {
                self.guards(condition)
                    && !then.reads_variable(self.condition)
                    && self.guards(otherwise)
            }

            other => other.children().into_iter().all(|child| self.guards(child)),
        }
    }

    /// Whether the expression settles the condition before anything else.
    fn leads(&self, expression: &Expression) -> bool {
        match expression {
            Expression::Variable(variable) => *variable == self.condition,
            Expression::Logical { and, left, .. } => *and == self.and && self.leads(left),
            _ => false,
        }
    }

    pub fn repeat_in(&self, statement: &mut Statement) {
        let remembered = Expression::Variable(self.remembered);
        for operand in statement.operands_mut() {
            replace_in(operand, &remembered, &self.value);
        }
    }

    pub fn joined(self) -> Statement {
        let mut rest = self.rest;
        replace_in(
            &mut rest,
            &Expression::Variable(self.remembered),
            &self.value,
        );

        Statement::Assign {
            target: self.condition,
            value: Expression::Logical {
                and: self.and,
                left: Box::new(Expression::Variable(self.condition)),
                right: Box::new(rest),
            },
        }
    }
}
