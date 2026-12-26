//! What calling a program function can change, so that code can be moved past the call.

use std::collections::{BTreeMap, BTreeSet};

use disassembler::Address;

use crate::tree::{Expression, Function, Statement, Variable};

/// The effects of each function, or `None` if it runs page code, which could call back into
/// any part of the program.
pub struct Effects(BTreeMap<Address, Option<Total>>);

struct Total {
    /// Variables of other functions.
    assigned: BTreeSet<Variable>,
    stores: bool,
}

#[derive(Default)]
struct Direct {
    assigned: BTreeSet<Variable>,
    called: BTreeSet<Address>,
    stores: bool,
    runs_page_code: bool,
}

impl Effects {
    pub fn new(program: &Function) -> Self {
        let direct: BTreeMap<Address, Direct> = program
            .walk()
            .into_iter()
            .map(|function| (function.entry, Direct::of(function)))
            .collect();

        let entries = direct.keys().copied();
        Self(
            entries
                .map(|entry| (entry, total(entry, &direct)))
                .collect(),
        )
    }

    /// Whether evaluating the expression might assign the variable.
    pub fn may_assign(&self, expression: &Expression, variable: Variable) -> bool {
        let own = match expression {
            Expression::Invoke { entry, .. } => self.0[entry]
                .as_ref()
                .is_none_or(|total| total.assigned.contains(&variable)),
            other => runs_page_code(other),
        };
        own || expression
            .children()
            .into_iter()
            .any(|child| self.may_assign(child, variable))
    }

    /// Whether evaluating the expression changes nothing at all.
    pub fn is_pure(&self, expression: &Expression) -> bool {
        let own = match expression {
            Expression::Invoke { entry, .. } => self.0[entry]
                .as_ref()
                .is_some_and(|total| total.assigned.is_empty() && !total.stores),
            other => !runs_page_code(other),
        };
        own && expression
            .children()
            .into_iter()
            .all(|child| self.is_pure(child))
    }
}

/// Adds up a function's own effects and those of everything it calls.
fn total(entry: Address, direct: &BTreeMap<Address, Direct>) -> Option<Total> {
    let mut assigned = BTreeSet::new();
    let mut stores = false;
    let mut visited = BTreeSet::new();
    let mut pending = vec![entry];

    while let Some(function) = pending.pop() {
        if !visited.insert(function) {
            continue;
        }

        let effects = &direct[&function];
        if effects.runs_page_code {
            return None;
        }

        assigned.extend(&effects.assigned);
        stores |= effects.stores;
        pending.extend(&effects.called);
    }
    Some(Total { assigned, stores })
}

impl Direct {
    fn of(function: &Function) -> Self {
        let mut found = Self::default();
        for statement in &function.body {
            found.statement(statement);
        }

        found
            .assigned
            .retain(|variable| variable.owner != function.entry);
        found
    }

    fn statement(&mut self, statement: &Statement) {
        if let Statement::Assign { target, .. } = statement {
            self.assigned.insert(*target);
        }
        self.stores |= matches!(statement, Statement::Store { .. });

        for expression in statement.expressions() {
            self.expression(expression);
        }
        for inner in statement.blocks().into_iter().flatten() {
            self.statement(inner);
        }
    }

    fn expression(&mut self, expression: &Expression) {
        if let Expression::Invoke { entry, .. } = expression {
            self.called.insert(*entry);
        }
        self.runs_page_code |= runs_page_code(expression);

        for child in expression.children() {
            self.expression(child);
        }
    }
}

/// Whether the expression itself, leaving its children aside, calls something of the page's.
fn runs_page_code(expression: &Expression) -> bool {
    match expression {
        Expression::Call { .. } | Expression::Method { .. } | Expression::Eval(_) => true,
        Expression::New { constructor, .. } => !constructor.is_plain_constructor(),
        _ => false,
    }
}
