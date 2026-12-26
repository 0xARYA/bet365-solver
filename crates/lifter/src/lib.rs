//! Recovers the control flow of a disassembled program and turns its register code into
//! expressions over scoped variables.

mod arrange;
mod chain;
mod constants;
mod control_flow;
mod effects;
mod fold;
mod guarded;
mod lift;
mod liveness;
mod scope;
mod simplify;
mod tree;

use anyhow::{Result, bail};
use disassembler::Program;
use extractor::Registers;

pub use tree::{Block, Expression, Function, Statement, Variable};

/// The program with one statement per instruction, for code that must behave exactly alike.
/// Every function is declared inside the entry function.
pub fn transcribe(program: &Program, registers: &Registers) -> Result<Function> {
    let structure = control_flow::recover(program)?.without_unreachable();
    Ok(lift::lift(program, &structure, registers, true)?.program)
}

/// The program rewritten as readable expressions and statements.
pub fn lift(program: &Program, registers: &Registers) -> Result<Function> {
    let structure = control_flow::recover(program)?.without_unreachable();
    let lift::Lifted {
        mut program,
        captured,
    } = lift::lift(program, &structure, registers, false)?;

    let effects = effects::Effects::new(&program);

    for _ in 0..ROUNDS {
        let before = program.clone();
        fold::fold(&mut program, &captured, &effects);
        simplify::simplify(&mut program, &captured);

        if program == before {
            return Ok(program);
        }
    }
    bail!("folding did not settle within {ROUNDS} rounds")
}

/// Each round only shrinks the program, so this is far above what any build needs.
const ROUNDS: usize = 64;
