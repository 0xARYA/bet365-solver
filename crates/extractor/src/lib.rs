//! Recovers the parameters of a build's virtual machine from the interpreter script.
//!
//! Opcode numbers, the string key and the special registers differ per build, so each one is
//! read from what the interpreter code does, never from identifier names or handler order.

mod classify;
mod handler;
mod locate;
mod opcode;
mod operand;
mod registers;
mod syntax;
mod table;

use std::collections::BTreeMap;

use anyhow::{Result, bail, ensure};
use oxc::{allocator::Allocator, parser::Parser, span::SourceType};

pub use opcode::{BinaryOp, Op};
pub use registers::{Preset, Registers};

#[derive(Debug, Clone)]
pub struct Machine {
    pub opcodes: BTreeMap<u8, Op>,
    pub string_key: u8,
    pub registers: Registers,
    pub bytecode: Vec<u8>,
}

pub fn extract(script: &str) -> Result<Machine> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, script, SourceType::cjs()).parse();
    ensure!(parsed.diagnostics.is_empty(), "script does not parse");

    let located = locate::locate(&parsed.program)?;
    let table = table::read(
        &parsed.program,
        &located.interpreter,
        &located.handler_table,
    )?;
    let registers = registers::read(&parsed.program, &located.interpreter)?;

    Ok(Machine {
        opcodes: table.opcodes,
        string_key: table.string_key,
        registers,
        bytecode: located.bytecode,
    })
}

fn only<T: Copy + PartialEq + std::fmt::Debug>(what: &str, found: &[T]) -> Result<T> {
    match found {
        [first, rest @ ..] if rest.iter().all(|other| other == first) => Ok(*first),
        _ => bail!("expected exactly one {what}, found {found:?}"),
    }
}
