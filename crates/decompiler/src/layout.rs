//! Decides where each variable is declared.
//!
//! A register is reused for unrelated values, so a variable may be declared several times, in
//! blocks that cannot see each other. It is declared at an assignment when no value from
//! before that assignment is read after it; otherwise at the top of its function.

use std::collections::{BTreeMap, BTreeSet};

use disassembler::Address;
use lifter::{Expression, Function, Statement, Variable};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Declaration {
    Constant,
    Variable,
    /// In the header of the `for` loop the assignment starts.
    Counter,
}

pub struct Layout {
    declarations: BTreeMap<Identity, Declaration>,
    leading: BTreeMap<Address, Vec<Variable>>,
    shared: BTreeSet<Variable>,
}

/// Statements are told apart by where they are, since equal ones can occur twice.
type Identity = *const Statement;

impl Layout {
    pub fn new(program: &Function) -> Self {
        let mut layout = Self::empty();

        layout.find_shared(program);
        for function in program.walk() {
            layout.function(function);
        }
        layout.state(program);
        layout
    }

    /// Declares nothing.
    pub fn empty() -> Self {
        Self {
            declarations: BTreeMap::new(),
            leading: BTreeMap::new(),
            shared: BTreeSet::new(),
        }
    }

    pub fn declaration(&self, statement: &Statement) -> Option<Declaration> {
        self.declarations
            .get(&std::ptr::from_ref(statement))
            .copied()
    }

    /// The variables to declare at the top of a function.
    pub fn leading(&self, function: Address) -> &[Variable] {
        self.leading.get(&function).map_or(&[], Vec::as_slice)
    }

    /// Whether functions other than its owner use the variable.
    pub fn is_shared(&self, variable: Variable) -> bool {
        self.shared.contains(&variable)
    }

    fn find_shared(&mut self, program: &Function) {
        for function in program.walk() {
            let used = variables(&function.body).into_iter();
            self.shared
                .extend(used.filter(|variable| variable.owner != function.entry));
        }
    }

    fn function(&mut self, function: &Function) {
        let mut leading = Vec::new();

        for variable in variables_within(function) {
            if variable.owner != function.entry || function.parameters.contains(&variable) {
                continue;
            }
            match place(&function.body, variable) {
                Some(places) if !self.is_shared(variable) => self.declarations.extend(places),
                _ => leading.push(variable),
            }
        }
        self.leading.insert(function.entry, leading);
    }

    /// Declares shared variables where the program first sets them, unless a function that
    /// uses the variable may have run by then.
    fn state(&mut self, program: &Function) {
        let uses: BTreeMap<Address, Uses> = program
            .walk()
            .into_iter()
            .map(|function| (function.entry, Uses::of(function)))
            .collect();

        let mut entered = BTreeSet::new();
        let mut seen = BTreeSet::new();

        for statement in &program.body {
            enter(references(statement), &uses, &mut entered);

            if let Statement::Assign { target, .. } = statement
                && replaces(statement, *target)
                && !seen.contains(target)
                && !entered
                    .iter()
                    .any(|function| uses[function].variables.contains(target))
            {
                self.declare_shared(program, *target, statement);
            }
            seen.extend(statement.variables());
        }
    }

    fn declare_shared(&mut self, program: &Function, variable: Variable, at: &Statement) {
        let leading = self.leading.get_mut(&program.entry).expect("just laid out");

        if leading.contains(&variable) {
            leading.retain(|other| *other != variable);
            self.declarations
                .insert(at, declaration(assignments_in(program, variable)));
        }
    }
}

struct Uses {
    variables: BTreeSet<Variable>,
    functions: BTreeSet<Address>,
}

impl Uses {
    fn of(function: &Function) -> Self {
        Self {
            variables: variables(&function.body),
            functions: function.body.iter().flat_map(references).collect(),
        }
    }
}

/// Adds functions, and all they can call in turn, to those that may have run.
fn enter(
    functions: BTreeSet<Address>,
    uses: &BTreeMap<Address, Uses>,
    entered: &mut BTreeSet<Address>,
) {
    for function in functions {
        if entered.insert(function) {
            enter(uses[&function].functions.clone(), uses, entered);
        }
    }
}

/// The functions a statement calls or hands out.
fn references(statement: &Statement) -> BTreeSet<Address> {
    fn collect(expression: &Expression, found: &mut BTreeSet<Address>) {
        if let Expression::Function(entry) | Expression::Invoke { entry, .. } = expression {
            found.insert(*entry);
        }
        for child in expression.children() {
            collect(child, found);
        }
    }

    let mut found = BTreeSet::new();
    for expression in statement.expressions() {
        collect(expression, &mut found);
    }
    for inner in statement.blocks().into_iter().flatten() {
        found.extend(references(inner));
    }
    found
}

/// How many statements run before the program first calls or hands out one of its functions.
pub fn initial_state(body: &[Statement]) -> usize {
    body.iter()
        .position(|statement| !references(statement).is_empty())
        .unwrap_or(body.len())
}

/// Where to declare the variable so that every use in the block is covered, if possible.
fn place(block: &[Statement], variable: Variable) -> Option<BTreeMap<Identity, Declaration>> {
    let mentions = |statement: &Statement| statement.mentions(variable);

    let mut places = BTreeMap::new();
    let mut unscoped = Vec::new();
    let mut at = 0;

    while at < block.len() {
        let statement = &block[at];

        if replaces(statement, variable) {
            let end = (at + 1..block.len())
                .find(|next| replaces(&block[*next], variable))
                .unwrap_or(block.len());
            let rest = &block[at + 1..end];

            match rest {
                [first, others @ ..]
                    if counts(statement, first) && !others.iter().any(mentions) =>
                {
                    places.insert(std::ptr::from_ref(statement), Declaration::Counter);
                }
                _ => unscoped.push(&block[at..end]),
            }
            at = end;
            continue;
        }

        if mentions(statement) {
            places.extend(place_nested(statement, variable)?);
        }
        at += 1;
    }

    if let Some([first, ..]) = unscoped.first() {
        let count = unscoped
            .iter()
            .copied()
            .flatten()
            .map(|statement| assignments(statement, variable))
            .sum();
        places.insert(first, declaration(count));
    }
    Some(places)
}

/// Places the variable inside each nested block, if the statement itself does not use it.
fn place_nested(
    statement: &Statement,
    variable: Variable,
) -> Option<BTreeMap<Identity, Declaration>> {
    let nested: Vec<_> = statement
        .blocks()
        .into_iter()
        .map(|block| place(block, variable))
        .collect::<Option<_>>()?;

    let uses_directly = statement
        .expressions()
        .into_iter()
        .any(|expression| expression.reads_variable(variable));
    let assigns = matches!(statement, Statement::Assign { target, .. } if *target == variable);

    (!uses_directly && !assigns).then(|| nested.into_iter().flatten().collect())
}

/// Whether the statement gives the variable a value that does not depend on its old one.
fn replaces(statement: &Statement, variable: Variable) -> bool {
    matches!(
        statement,
        Statement::Assign { target, value }
            if *target == variable && !value.reads_variable(variable)
    )
}

/// Whether the two statements together are a `for` loop: `i = 0; while (i < n) { ... i += 1 }`.
pub fn counts(initial: &Statement, repeated: &Statement) -> bool {
    let Statement::Assign { target, .. } = initial else {
        return false;
    };
    let Statement::While { condition, body } = repeated else {
        return false;
    };
    let Some((
        Statement::Assign {
            target: stepped,
            value,
        },
        rest,
    )) = body.split_last()
    else {
        return false;
    };

    replaces(initial, *target)
        && stepped == target
        && steps(value, *target)
        && condition.reads_variable(*target)
        && !rest.iter().any(continues)
}

/// `variable + 1` and the like.
fn steps(value: &Expression, variable: Variable) -> bool {
    matches!(
        value,
        Expression::Binary { left, right, .. }
            if **left == Expression::Variable(variable) && matches!(**right, Expression::Literal(_))
    )
}

/// Whether a `continue` in the statement would skip the rest of the enclosing loop's body.
fn continues(statement: &Statement) -> bool {
    match statement {
        Statement::Continue => true,
        Statement::While { .. } => false,
        other => other.blocks().into_iter().flatten().any(continues),
    }
}

fn declaration(assignments: usize) -> Declaration {
    if assignments == 1 {
        Declaration::Constant
    } else {
        Declaration::Variable
    }
}

/// How many statements assign the variable, nested blocks included.
pub fn assignments(statement: &Statement, variable: Variable) -> usize {
    let own = matches!(statement, Statement::Assign { target, .. } if *target == variable);
    let nested = statement.blocks().into_iter().flatten();

    usize::from(own)
        + nested
            .map(|inner| assignments(inner, variable))
            .sum::<usize>()
}

fn assignments_in(program: &Function, variable: Variable) -> usize {
    program
        .walk()
        .into_iter()
        .flat_map(|function| &function.body)
        .map(|statement| assignments(statement, variable))
        .sum()
}

/// Every variable a function and the functions declared inside it use.
fn variables_within(function: &Function) -> BTreeSet<Variable> {
    let walked = function.walk().into_iter();
    walked.flat_map(|inner| variables(&inner.body)).collect()
}

fn variables(body: &[Statement]) -> BTreeSet<Variable> {
    body.iter().flat_map(Statement::variables).collect()
}
