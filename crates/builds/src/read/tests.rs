use std::path::Path;

use anyhow::Result;
use disassembler::{Instruction, Literal, Program};
use extractor::Registers;

use crate::Build;

#[test]
#[ignore = "needs captures"]
fn follows_values_that_rotate() {
    let mut casino = Captured::new("gtk2.js");
    let original = casino.build().unwrap();

    assert_eq!(original.exempt_version, [0x7f, 0]);

    casino.replace_number(45.0, 46.0);
    casino.replace_number(157.0, 9.0);
    casino.replace_number(40503.0, 7.0);
    let rotated = casino.build().unwrap();

    assert_eq!(rotated.key[0], 46);
    assert_eq!(rotated.key[1..], original.key[1..]);
    assert_eq!(rotated.stamps, [9, 66, 231]);
    assert_eq!(rotated.window_salt, 7);
}

/// A captured script in disassembled form, to be edited into other builds.
struct Captured {
    program: Program,
    registers: Registers,
}

impl Captured {
    fn new(name: &str) -> Self {
        let parts = extractor::extract(&captured_script(name)).unwrap();
        Self {
            program: disassembler::disassemble(&parts).unwrap(),
            registers: parts.registers,
        }
    }

    fn build(&self) -> Result<Build> {
        Build::from_program(&self.program, &self.registers)
    }

    /// Changes the first load of a number.
    fn replace_number(&mut self, from: f64, to: f64) {
        let mut instructions = self.program.instructions.iter_mut();
        let value = instructions.find_map(|(_, instruction)| match instruction {
            Instruction::Load { value, .. } if *value == Literal::Number(from) => Some(value),
            _ => None,
        });
        *value.unwrap() = Literal::Number(to);
    }
}

fn captured_script(name: &str) -> String {
    let captures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../captures/2026-12-25");
    std::fs::read_to_string(captures.join(name)).unwrap()
}
