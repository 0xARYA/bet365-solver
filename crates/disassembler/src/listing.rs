//! Assembly-style text: one instruction per line, destination operand first.

use std::{
    collections::BTreeSet,
    fmt::{Display, Formatter, Result, Write},
};

use extractor::BinaryOp;

use crate::{
    Program,
    instruction::{Address, Instruction, Literal, Register},
};

/// The name a listing gives to a jump target or function entry.
fn label(address: Address) -> String {
    format!("L{}", offset(address))
}

/// A bytecode offset as listings print it.
pub fn offset(address: Address) -> String {
    format!("{address:05x}")
}

impl Display for Program {
    fn fmt(&self, f: &mut Formatter) -> Result {
        let labelled: BTreeSet<Address> = self.targets().collect();

        for (address, instruction) in &self.instructions {
            if labelled.contains(address) {
                writeln!(f, "{}:", label(*address))?;
            }
            writeln!(f, "  {}  {instruction}", offset(*address))?;
        }
        Ok(())
    }
}

impl Display for Instruction {
    fn fmt(&self, f: &mut Formatter) -> Result {
        let (mnemonic, operands) = self.parts();
        if operands.is_empty() {
            f.write_str(mnemonic)
        } else {
            write!(f, "{mnemonic:<8}{operands}")
        }
    }
}

impl Instruction {
    fn parts(&self) -> (&'static str, String) {
        match self {
            Self::Load { into, value } => ("load", format!("r{into}, {value}")),
            Self::Array { into, items } => ("array", format!("r{into}, [{}]", list(items))),
            Self::Move { into, from } => ("mov", format!("r{into}, r{from}")),
            Self::Eval { into, code } => ("eval", format!("r{into}, r{code}")),
            Self::Get { into, object, key } => ("get", format!("r{into}, r{object}[r{key}]")),
            Self::Set { object, key, value } => ("set", format!("r{object}[r{key}], r{value}")),

            Self::Binary {
                op,
                into,
                left,
                right,
            } => (mnemonic(*op), format!("r{into}, r{left}, r{right}")),

            Self::Call {
                into,
                function,
                this,
                arguments,
            } => (
                "call",
                format!("r{into}, r{function}, this=r{this}, [{}]", list(arguments)),
            ),

            Self::New {
                into,
                constructor,
                arguments,
            } => (
                "new",
                format!("r{into}, r{constructor}, [{}]", list(arguments)),
            ),

            Self::Closure {
                into,
                entry,
                parameters,
            } => (
                "closure",
                format!("r{into}, {}, [{}]", label(*entry), list(parameters)),
            ),

            Self::CallVm {
                into,
                entry,
                arguments,
            } => {
                let bindings = arguments
                    .iter()
                    .map(|binding| format!("r{}=r{}", binding.parameter, binding.argument));
                (
                    "callvm",
                    format!("r{into}, {}, [{}]", label(*entry), join(bindings)),
                )
            }

            Self::Return { value, shared } => ("ret", format!("r{value}, [{}]", list(shared))),
            Self::Jump { target } => ("jmp", label(*target)),

            Self::Branch {
                condition,
                when,
                target,
            } => (
                if *when { "jnz" } else { "jz" },
                format!("r{condition}, {}", label(*target)),
            ),

            Self::Throw { value } => ("throw", format!("r{value}")),
            Self::Exit => ("exit", String::new()),

            Self::Try {
                error,
                catch,
                finally,
                resume,
            } => (
                "try",
                format!(
                    "r{error}, catch={}, finally={}, resume={}",
                    label(*catch),
                    label(*finally),
                    label(*resume)
                ),
            ),

            Self::EndRegion => ("leave", String::new()),
        }
    }
}

fn mnemonic(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Equal => "eq",
        BinaryOp::NotEqual => "ne",
        BinaryOp::StrictEqual => "seq",
        BinaryOp::StrictNotEqual => "sne",
        BinaryOp::Less => "lt",
        BinaryOp::Greater => "gt",
        BinaryOp::LessEqual => "le",
        BinaryOp::GreaterEqual => "ge",
        BinaryOp::Add => "add",
        BinaryOp::Subtract => "sub",
        BinaryOp::Multiply => "mul",
        BinaryOp::Divide => "div",
        BinaryOp::Remainder => "rem",
        BinaryOp::BitAnd => "and",
        BinaryOp::BitOr => "or",
        BinaryOp::BitXor => "xor",
        BinaryOp::ShiftLeft => "shl",
        BinaryOp::ShiftRight => "shr",
        BinaryOp::ShiftRightUnsigned => "ushr",
    }
}

/// Literals print as JavaScript source.
impl Display for Literal {
    fn fmt(&self, f: &mut Formatter) -> Result {
        match self {
            Self::Number(number) => write!(f, "{number}"),
            Self::String(text) => {
                f.write_char('"')?;
                text.chars()
                    .try_for_each(|character| escape(f, character))?;
                f.write_char('"')
            }
        }
    }
}

fn escape(f: &mut Formatter, character: char) -> Result {
    match character {
        '"' => f.write_str("\\\""),
        '\\' => f.write_str("\\\\"),
        '\n' => f.write_str("\\n"),
        '\r' => f.write_str("\\r"),
        '\t' => f.write_str("\\t"),
        other if other.is_control() => write!(f, "\\u{:04x}", other as u32),
        other => f.write_char(other),
    }
}

fn list(registers: &[Register]) -> String {
    join(registers.iter().map(|register| format!("r{register}")))
}

fn join(parts: impl Iterator<Item = String>) -> String {
    parts.collect::<Vec<_>>().join(", ")
}
