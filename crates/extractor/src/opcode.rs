use oxc::syntax::operator::BinaryOperator;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Op {
    String,
    Byte,
    Double,
    Int32,
    Array,
    Move,
    Eval,
    Get,
    Set,
    Binary(BinaryOp),
    Call,
    New,
    Closure,
    CallVm,
    Return,
    Jump,
    JumpIfTrue,
    JumpIfFalse,
    Throw,
    Exit,
    Try,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BinaryOp {
    Equal,
    NotEqual,
    StrictEqual,
    StrictNotEqual,
    Less,
    Greater,
    LessEqual,
    GreaterEqual,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    BitAnd,
    BitOr,
    BitXor,
    ShiftLeft,
    ShiftRight,
    ShiftRightUnsigned,
}

impl BinaryOp {
    pub(crate) fn from_js(operator: BinaryOperator) -> Option<Self> {
        use BinaryOperator as Js;

        Some(match operator {
            Js::Equality => Self::Equal,
            Js::Inequality => Self::NotEqual,
            Js::StrictEquality => Self::StrictEqual,
            Js::StrictInequality => Self::StrictNotEqual,
            Js::LessThan => Self::Less,
            Js::GreaterThan => Self::Greater,
            Js::LessEqualThan => Self::LessEqual,
            Js::GreaterEqualThan => Self::GreaterEqual,
            Js::Addition => Self::Add,
            Js::Subtraction => Self::Subtract,
            Js::Multiplication => Self::Multiply,
            Js::Division => Self::Divide,
            Js::Remainder => Self::Remainder,
            Js::BitwiseAnd => Self::BitAnd,
            Js::BitwiseOR => Self::BitOr,
            Js::BitwiseXOR => Self::BitXor,
            Js::ShiftLeft => Self::ShiftLeft,
            Js::ShiftRight => Self::ShiftRight,
            Js::ShiftRightZeroFill => Self::ShiftRightUnsigned,
            _ => return None,
        })
    }

    /// The equivalent operator once the operands are swapped back into instruction order.
    pub(crate) fn with_swapped_operands(self) -> Option<Self> {
        match self {
            Self::Less => Some(Self::Greater),
            Self::Greater => Some(Self::Less),
            Self::LessEqual => Some(Self::GreaterEqual),
            Self::GreaterEqual => Some(Self::LessEqual),
            _ => None,
        }
    }
}
