use disassembler::{Address, BinaryOp, Literal, Register};
use smallvec::{SmallVec, smallvec};

/// A register as one function sees it; registers are reused, so the owner tells them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Variable {
    pub owner: Address,
    pub register: Register,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub entry: Address,
    pub parameters: Vec<Variable>,
    /// Functions that use this function's variables, so must be declared inside it.
    pub functions: Vec<Function>,
    pub body: Block,
}

impl Function {
    /// The function and every function declared inside it, outermost first.
    pub fn walk(&self) -> Vec<&Function> {
        let inner = self.functions.iter().flat_map(Self::walk);
        std::iter::once(self).chain(inner).collect()
    }
}

pub type Block = Vec<Statement>;

/// The parts of one node. Nearly every node has few, so listing them does not allocate.
pub type Parts<T> = SmallVec<[T; 4]>;

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    Assign {
        target: Variable,
        value: Expression,
    },
    Store {
        object: Expression,
        property: Expression,
        value: Expression,
    },
    Evaluate(Expression),
    If {
        condition: Expression,
        then: Block,
        otherwise: Block,
    },
    While {
        condition: Expression,
        body: Block,
    },
    Break,
    Continue,
    Try {
        body: Block,
        catch: Block,
        finally: Block,
    },
    /// Lets the caller see these registers after the next return. Only transcribed code has
    /// it; elsewhere shared registers are variables of an outer function.
    Share(Vec<Register>),
    Return(Expression),
    Throw(Expression),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expression {
    Variable(Variable),
    Literal(Literal),
    Boolean(bool),
    Undefined,
    This,
    Window,
    /// The value a `catch` block received.
    Caught,
    /// A reference to a program function, as closures are created.
    Function(Address),
    Array(Vec<Expression>),
    /// `{ name: value, ... }`
    Object(Vec<(String, Expression)>),
    Member {
        object: Box<Expression>,
        property: Box<Expression>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expression>,
        right: Box<Expression>,
    },
    Not(Box<Expression>),
    /// `left && right` when `and`, otherwise `left || right`.
    Logical {
        and: bool,
        left: Box<Expression>,
        right: Box<Expression>,
    },
    Conditional {
        condition: Box<Expression>,
        then: Box<Expression>,
        otherwise: Box<Expression>,
    },
    /// `function.call(this, ...arguments)`.
    Call {
        function: Box<Expression>,
        this: Box<Expression>,
        arguments: Vec<Expression>,
    },
    /// `object[property](...arguments)`.
    Method {
        object: Box<Expression>,
        property: Box<Expression>,
        arguments: Vec<Expression>,
    },
    New {
        constructor: Box<Expression>,
        arguments: Vec<Expression>,
    },
    /// A direct call of a program function.
    Invoke {
        entry: Address,
        arguments: Vec<Expression>,
    },
    Eval(Box<Expression>),
}

impl Expression {
    /// Direct sub-expressions in evaluation order.
    pub fn children(&self) -> Parts<&Expression> {
        match self {
            Self::Array(items) => items.iter().collect(),
            Self::Object(properties) => properties.iter().map(|(_, value)| value).collect(),
            Self::Member { object, property } => smallvec![object.as_ref(), property.as_ref()],
            Self::Binary { left, right, .. } | Self::Logical { left, right, .. } => {
                smallvec![left.as_ref(), right.as_ref()]
            }
            Self::Not(inner) | Self::Eval(inner) => smallvec![inner.as_ref()],
            Self::Conditional {
                condition,
                then,
                otherwise,
            } => smallvec![condition.as_ref(), then.as_ref(), otherwise.as_ref()],
            Self::Call {
                function,
                this,
                arguments,
            } => [function.as_ref(), this.as_ref()]
                .into_iter()
                .chain(arguments)
                .collect(),
            Self::Method {
                object,
                property,
                arguments,
            } => [object.as_ref(), property.as_ref()]
                .into_iter()
                .chain(arguments)
                .collect(),
            Self::New {
                constructor,
                arguments,
            } => std::iter::once(constructor.as_ref())
                .chain(arguments)
                .collect(),
            Self::Invoke { arguments, .. } => arguments.iter().collect(),
            _ => smallvec![],
        }
    }

    pub fn children_mut(&mut self) -> Parts<&mut Expression> {
        match self {
            Self::Array(items) => items.iter_mut().collect(),
            Self::Object(properties) => properties.iter_mut().map(|(_, value)| value).collect(),
            Self::Member { object, property } => smallvec![object.as_mut(), property.as_mut()],
            Self::Binary { left, right, .. } | Self::Logical { left, right, .. } => {
                smallvec![left.as_mut(), right.as_mut()]
            }
            Self::Not(inner) | Self::Eval(inner) => smallvec![inner.as_mut()],
            Self::Conditional {
                condition,
                then,
                otherwise,
            } => smallvec![condition.as_mut(), then.as_mut(), otherwise.as_mut()],
            Self::Call {
                function,
                this,
                arguments,
            } => [function.as_mut(), this.as_mut()]
                .into_iter()
                .chain(arguments)
                .collect(),
            Self::Method {
                object,
                property,
                arguments,
            } => [object.as_mut(), property.as_mut()]
                .into_iter()
                .chain(arguments)
                .collect(),
            Self::New {
                constructor,
                arguments,
            } => std::iter::once(constructor.as_mut())
                .chain(arguments)
                .collect(),
            Self::Invoke { arguments, .. } => arguments.iter_mut().collect(),
            _ => smallvec![],
        }
    }

    /// Whether the test holds for the expression or any part of it.
    pub fn any(&self, test: &impl Fn(&Self) -> bool) -> bool {
        test(self) || self.children().into_iter().any(|child| child.any(test))
    }

    pub fn reads_variable(&self, variable: Variable) -> bool {
        self.any(&|part| *part == Self::Variable(variable))
    }

    /// Every variable the expression reads.
    pub fn reads(&self) -> Vec<Variable> {
        let mut found = Vec::new();
        self.add_reads(&mut found);
        found
    }

    /// Adds the variables the expression reads to a collection the caller already has.
    pub fn add_reads(&self, found: &mut impl Extend<Variable>) {
        match self {
            Self::Variable(variable) => found.extend([*variable]),
            _ => {
                for child in self.children() {
                    child.add_reads(found);
                }
            }
        }
    }

    /// Replaces every occurrence of `known` with `value`.
    pub(crate) fn replace(&mut self, known: &Self, value: &Self) {
        if self == known {
            *self = value.clone();
            return;
        }
        for child in self.children_mut() {
            child.replace(known, value);
        }
    }

    /// Whether evaluating it only reads: it can be repeated, or swapped with another read,
    /// without a difference. Assumes page getters and conversions have no side effects.
    pub fn is_inert(&self) -> bool {
        match self {
            Self::Variable(_) => true,
            Self::Array(_)
            | Self::Object(_)
            | Self::Member { .. }
            | Self::Binary { .. }
            | Self::Not(_)
            | Self::Logical { .. }
            | Self::Conditional { .. } => self.children().into_iter().all(Self::is_inert),
            Self::New { constructor, .. } if constructor.is_plain_constructor() => {
                self.children().into_iter().all(Self::is_inert)
            }
            other => other.is_constant(),
        }
    }

    /// A built-in whose `new` does nothing but create a value.
    pub fn is_plain_constructor(&self) -> bool {
        self.is_built_in(&["Array", "Object", "RegExp"])
    }

    /// Whether this is `window.name` for one of the names.
    pub fn is_built_in(&self, names: &[&str]) -> bool {
        let Self::Member { object, property } = self else {
            return false;
        };
        let Self::Literal(Literal::String(name)) = property.as_ref() else {
            return false;
        };
        **object == Self::Window && names.contains(&name.as_str())
    }

    /// Whether the value is the same wherever it is evaluated within one function call.
    pub fn is_constant(&self) -> bool {
        matches!(
            self,
            Self::Literal(_)
                | Self::Boolean(_)
                | Self::Undefined
                | Self::This
                | Self::Window
                | Self::Caught
                | Self::Function(_)
        )
    }
}

impl Statement {
    /// The expressions the statement itself evaluates once, in evaluation order.
    pub fn operands(&self) -> Parts<&Expression> {
        match self {
            Self::Assign { value, .. } => smallvec![value],
            Self::Store {
                object,
                property,
                value,
            } => smallvec![object, property, value],
            Self::Evaluate(value) | Self::Return(value) | Self::Throw(value) => smallvec![value],
            Self::If { condition, .. } => smallvec![condition],
            _ => smallvec![],
        }
    }

    pub fn operands_mut(&mut self) -> Parts<&mut Expression> {
        match self {
            Self::Assign { value, .. } => smallvec![value],
            Self::Store {
                object,
                property,
                value,
            } => smallvec![object, property, value],
            Self::Evaluate(value) | Self::Return(value) | Self::Throw(value) => smallvec![value],
            Self::If { condition, .. } => smallvec![condition],
            _ => smallvec![],
        }
    }

    /// Every expression of the statement itself, a loop's condition included.
    pub fn expressions(&self) -> Parts<&Expression> {
        match self {
            Self::While { condition, .. } => smallvec![condition],
            other => other.operands(),
        }
    }

    pub fn expressions_mut(&mut self) -> Parts<&mut Expression> {
        match self {
            Self::While { condition, .. } => smallvec![condition],
            other => other.operands_mut(),
        }
    }

    pub fn blocks(&self) -> Parts<&Block> {
        match self {
            Self::If {
                then, otherwise, ..
            } => smallvec![then, otherwise],
            Self::While { body, .. } => smallvec![body],
            Self::Try {
                body,
                catch,
                finally,
            } => smallvec![body, catch, finally],
            _ => smallvec![],
        }
    }

    pub fn blocks_mut(&mut self) -> Parts<&mut Block> {
        match self {
            Self::If {
                then, otherwise, ..
            } => smallvec![then, otherwise],
            Self::While { body, .. } => smallvec![body],
            Self::Try {
                body,
                catch,
                finally,
            } => smallvec![body, catch, finally],
            _ => smallvec![],
        }
    }

    /// Whether the statement reads or assigns the variable, nested blocks included.
    pub fn mentions(&self, variable: Variable) -> bool {
        matches!(self, Self::Assign { target, .. } if *target == variable)
            || self
                .expressions()
                .into_iter()
                .any(|expression| expression.reads_variable(variable))
            || self
                .blocks()
                .into_iter()
                .flatten()
                .any(|inner| inner.mentions(variable))
    }

    /// Every variable the statement reads or assigns, nested blocks included.
    pub fn variables(&self) -> Vec<Variable> {
        let mut found = Vec::new();
        self.add_variables(&mut found);
        found
    }

    fn add_variables(&self, found: &mut Vec<Variable>) {
        for expression in self.expressions() {
            expression.add_reads(found);
        }
        if let Self::Assign { target, .. } = self {
            found.push(*target);
        }
        for inner in self.blocks().into_iter().flatten() {
            inner.add_variables(found);
        }
    }
}
