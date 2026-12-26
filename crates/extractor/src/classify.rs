use anyhow::{Context, Result, bail};

use crate::{
    handler::{Behaviour, Effect, Value},
    opcode::{BinaryOp, Op},
    operand::Operand,
};

pub fn classify(behaviour: &Behaviour) -> Result<Op> {
    use Effect::*;
    use Operand::{Byte, Double, Int32, Registers, Values};
    use Value::{Bytecode, Call, Constructed, Eval, Function, Member};

    let effects = behaviour.effects.as_slice();

    Ok(match behaviour.operands.as_slice() {
        [Byte, Operand::String { .. }] if writes_operand(effects, 1) => Op::String,
        [Byte, Double] if writes_operand(effects, 1) => Op::Double,
        [Byte, Int32] if writes_operand(effects, 1) => Op::Int32,
        [Byte, Values] if writes_operand(effects, 1) => Op::Array,
        [Byte, Byte] if writes_operand(effects, 1) => Op::Byte,

        [Byte, Byte] => match written(effects)? {
            Eval(code) if is_register(code, 1) => Op::Eval,
            source if is_register(source, 1) => Op::Move,
            _ => bail!("unrecognised two-register handler"),
        },

        [Byte, Byte, Byte] => match effects {
            [WriteMember { object, key, value }]
                if is_register(object, 0) && is_register(key, 1) && is_register(value, 2) =>
            {
                Op::Set
            }
            _ => three_register_op(written(effects)?)?,
        },

        [Byte, Byte, Byte, Values] => match written(effects)? {
            Call(method, arguments) if is_apply(method, arguments) => Op::Call,
            _ => bail!("unrecognised call handler"),
        },
        [Byte, Byte, Values] if written(effects)? == &Constructed => Op::New,
        [Byte, Int32, Registers] if written(effects)? == &Function => Op::Closure,

        [Int32, Byte, Registers] if jumps_to_operand(effects, 0) => Op::CallVm,
        [Byte, Registers] if effects.first() == Some(&BuildSet) => Op::Return,
        [Int32] if jumps_to_operand(effects, 0) => Op::Jump,

        [Byte, Int32] => match effects {
            [
                Branch {
                    condition,
                    when,
                    target: Value::Operand(1),
                },
            ] if is_register(condition, 0) => {
                if *when {
                    Op::JumpIfTrue
                } else {
                    Op::JumpIfFalse
                }
            }
            _ => bail!("unrecognised branch handler"),
        },

        [Byte] => match effects {
            [Throw { value }] if is_register(value, 0) => Op::Throw,
            _ => bail!("unrecognised one-register handler"),
        },

        [] => match effects {
            [
                Jump {
                    target: Member(object, _),
                },
            ] if **object == Bytecode => Op::Exit,
            _ => bail!("unrecognised handler without operands"),
        },

        [Byte, Int32, Int32, Int32] => match effects {
            [
                Try {
                    catch: Value::Operand(1),
                    finally: Value::Operand(2),
                },
                resume,
            ] if *resume
                == (Jump {
                    target: Value::Operand(3),
                }) =>
            {
                Op::Try
            }
            _ => bail!("unrecognised try handler"),
        },

        operands => bail!("unrecognised operands {operands:?}"),
    })
}

fn three_register_op(value: &Value) -> Result<Op> {
    match value {
        Value::Member(object, key) if is_register(object, 1) && is_register(key, 2) => Ok(Op::Get),
        Value::Binary(operator, left, right) => {
            let op = BinaryOp::from_js(*operator).context("unsupported operator")?;

            if is_register(left, 1) && is_register(right, 2) {
                Ok(Op::Binary(op))
            } else if is_register(left, 2) && is_register(right, 1) {
                op.with_swapped_operands()
                    .map(Op::Binary)
                    .context("operator cannot be swapped")
            } else {
                bail!("binary handler does not combine its operands")
            }
        }
        _ => bail!("unrecognised three-register handler"),
    }
}

/// The value of the handler's only effect, a write to the register named by operand 0.
fn written(effects: &[Effect]) -> Result<&Value> {
    match effects {
        [
            Effect::WriteRegister {
                register: Value::Operand(0),
                value,
            },
        ] => Ok(value),
        _ => bail!("handler does not write a single register: {effects:?}"),
    }
}

fn writes_operand(effects: &[Effect], operand: usize) -> bool {
    written(effects).is_ok_and(|value| *value == Value::Operand(operand))
}

fn jumps_to_operand(effects: &[Effect], operand: usize) -> bool {
    matches!(effects, [Effect::Jump { target }] if *target == Value::Operand(operand))
}

fn is_register(value: &Value, operand: usize) -> bool {
    matches!(value, Value::Register(index) if **index == Value::Operand(operand))
}

/// Matches `registers[function].apply(registers[this], values)`.
fn is_apply(method: &Value, arguments: &[Value]) -> bool {
    let on_function = matches!(method, Value::Member(object, _) if is_register(object, 1));
    let with_this_and_values =
        matches!(arguments, [this, Value::Operand(3)] if is_register(this, 2));

    on_function && with_this_and_values
}
