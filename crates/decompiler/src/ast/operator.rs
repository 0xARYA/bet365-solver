use disassembler::BinaryOp;
use oxc::syntax::operator::{AssignmentOperator, BinaryOperator};

pub fn binary(op: BinaryOp) -> BinaryOperator {
    match op {
        BinaryOp::Equal => BinaryOperator::Equality,
        BinaryOp::NotEqual => BinaryOperator::Inequality,
        BinaryOp::StrictEqual => BinaryOperator::StrictEquality,
        BinaryOp::StrictNotEqual => BinaryOperator::StrictInequality,
        BinaryOp::Less => BinaryOperator::LessThan,
        BinaryOp::Greater => BinaryOperator::GreaterThan,
        BinaryOp::LessEqual => BinaryOperator::LessEqualThan,
        BinaryOp::GreaterEqual => BinaryOperator::GreaterEqualThan,
        BinaryOp::Add => BinaryOperator::Addition,
        BinaryOp::Subtract => BinaryOperator::Subtraction,
        BinaryOp::Multiply => BinaryOperator::Multiplication,
        BinaryOp::Divide => BinaryOperator::Division,
        BinaryOp::Remainder => BinaryOperator::Remainder,
        BinaryOp::BitAnd => BinaryOperator::BitwiseAnd,
        BinaryOp::BitOr => BinaryOperator::BitwiseOR,
        BinaryOp::BitXor => BinaryOperator::BitwiseXOR,
        BinaryOp::ShiftLeft => BinaryOperator::ShiftLeft,
        BinaryOp::ShiftRight => BinaryOperator::ShiftRight,
        BinaryOp::ShiftRightUnsigned => BinaryOperator::ShiftRightZeroFill,
    }
}

/// The operator that applies `op` to its target in place.
pub fn compound(op: BinaryOp) -> Option<AssignmentOperator> {
    match op {
        BinaryOp::Add => Some(AssignmentOperator::Addition),
        BinaryOp::Subtract => Some(AssignmentOperator::Subtraction),
        BinaryOp::Multiply => Some(AssignmentOperator::Multiplication),
        BinaryOp::Divide => Some(AssignmentOperator::Division),
        BinaryOp::Remainder => Some(AssignmentOperator::Remainder),
        BinaryOp::BitAnd => Some(AssignmentOperator::BitwiseAnd),
        BinaryOp::BitOr => Some(AssignmentOperator::BitwiseOR),
        BinaryOp::BitXor => Some(AssignmentOperator::BitwiseXOR),
        BinaryOp::ShiftLeft => Some(AssignmentOperator::ShiftLeft),
        BinaryOp::ShiftRight => Some(AssignmentOperator::ShiftRight),
        BinaryOp::ShiftRightUnsigned => Some(AssignmentOperator::ShiftRightZeroFill),
        _ => None,
    }
}
