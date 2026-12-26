use extractor::BinaryOp;
use smallvec::{SmallVec, smallvec};

pub type Register = u8;
/// Operand lists are short, so they are kept inside the instruction.
pub type RegisterList = SmallVec<[Register; 16]>;
pub type Address = u32;

#[derive(Debug, Clone, PartialEq)]
pub enum Literal {
    String(String),
    Number(f64),
}

impl From<u8> for Literal {
    fn from(value: u8) -> Self {
        Self::Number(value.into())
    }
}

impl From<f64> for Literal {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Instruction {
    Load {
        into: Register,
        value: Literal,
    },
    Array {
        into: Register,
        items: RegisterList,
    },
    Move {
        into: Register,
        from: Register,
    },
    Eval {
        into: Register,
        code: Register,
    },
    Get {
        into: Register,
        object: Register,
        key: Register,
    },
    Set {
        object: Register,
        key: Register,
        value: Register,
    },
    Binary {
        op: BinaryOp,
        into: Register,
        left: Register,
        right: Register,
    },
    Call {
        into: Register,
        function: Register,
        this: Register,
        arguments: RegisterList,
    },
    New {
        into: Register,
        constructor: Register,
        arguments: RegisterList,
    },
    Closure {
        into: Register,
        entry: Address,
        parameters: RegisterList,
    },
    CallVm {
        into: Register,
        entry: Address,
        arguments: SmallVec<[Binding; 8]>,
    },
    /// `shared` registers are copied back into the caller's frame.
    Return {
        value: Register,
        shared: RegisterList,
    },
    Jump {
        target: Address,
    },
    Branch {
        condition: Register,
        when: bool,
        target: Address,
    },
    Throw {
        value: Register,
    },
    Exit,
    Try {
        error: Register,
        catch: Address,
        finally: Address,
        resume: Address,
    },
    /// Ends the enclosing try, catch or finally region.
    EndRegion,
}

/// Copies a caller register into a register of the called function.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Binding {
    pub parameter: Register,
    pub argument: Register,
}

impl Instruction {
    pub fn targets(&self) -> SmallVec<[Address; 3]> {
        match *self {
            Self::Closure { entry, .. } | Self::CallVm { entry, .. } => smallvec![entry],
            Self::Jump { target } | Self::Branch { target, .. } => smallvec![target],
            Self::Try {
                catch,
                finally,
                resume,
                ..
            } => smallvec![catch, finally, resume],
            _ => smallvec![],
        }
    }

    /// The register this instruction assigns.
    pub fn written(&self) -> Option<Register> {
        match *self {
            Self::Load { into, .. }
            | Self::Array { into, .. }
            | Self::Move { into, .. }
            | Self::Eval { into, .. }
            | Self::Get { into, .. }
            | Self::Binary { into, .. }
            | Self::Call { into, .. }
            | Self::New { into, .. }
            | Self::Closure { into, .. }
            | Self::CallVm { into, .. } => Some(into),
            Self::Try { error, .. } => Some(error),
            _ => None,
        }
    }

    /// The registers whose values this instruction uses, in the order it uses them.
    pub fn read(&self) -> RegisterList {
        match self {
            Self::Array { items, .. } => items.clone(),
            Self::Move { from, .. } => smallvec![*from],
            Self::Eval { code, .. } => smallvec![*code],
            Self::Get { object, key, .. } => smallvec![*object, *key],
            Self::Set { object, key, value } => smallvec![*object, *key, *value],
            Self::Binary { left, right, .. } => smallvec![*left, *right],
            Self::Call {
                function,
                this,
                arguments,
                ..
            } => [*function, *this]
                .iter()
                .chain(arguments)
                .copied()
                .collect(),
            Self::New {
                constructor,
                arguments,
                ..
            } => std::iter::once(constructor)
                .chain(arguments)
                .copied()
                .collect(),
            Self::CallVm { arguments, .. } => {
                arguments.iter().map(|binding| binding.argument).collect()
            }
            Self::Return { value, .. } | Self::Throw { value } => smallvec![*value],
            Self::Branch { condition, .. } => smallvec![*condition],
            _ => smallvec![],
        }
    }
}
