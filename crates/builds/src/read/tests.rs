use std::path::Path;

use anyhow::Result;
use disassembler::{Instruction, Literal, Program};
use extractor::Registers;

use crate::{Build, Script};

#[test]
#[ignore = "needs captures"]
fn follows_values_that_rotate() {
    let mut casino = Captured::new("gtk2.js");
    let original = casino.build().unwrap();

    casino.replace_number(45.0, 46.0);
    casino.replace_number(157.0, 9.0);
    casino.replace_number(40503.0, 7.0);
    let rotated = casino.build().unwrap();

    assert_eq!(rotated.key[0], 46);
    assert_eq!(rotated.key[1..], original.key[1..]);
    assert_eq!(rotated.stamps, [9, 66, 231]);
    assert_eq!(rotated.window_salt, 7);
}

#[test]
#[ignore = "needs captures"]
fn tells_the_scripts_apart() {
    let script = |name| Captured::new(name).build().unwrap().script;

    assert_eq!(script("gtk2.js"), Script::Casino);
    assert_eq!(script("members.js"), Script::Members);
    assert_eq!(script("www.js"), Script::Sportsbook);
}

#[test]
#[ignore = "needs captures"]
fn refuses_a_script_it_cannot_name() {
    let mut casino = Captured::new("gtk2.js");
    let name = Literal::String("g".into());
    for (_, instruction) in &mut casino.program.instructions {
        if let Instruction::Load { value, .. } = instruction
            && *value == name
        {
            *value = Literal::String("q".into());
        }
    }

    let refused = casino.build().unwrap_err();
    assert!(
        refused.to_string().contains("unknown script"),
        "{refused:#}"
    );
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

    fn find(&mut self, matches: impl Fn(&Instruction) -> bool) -> &mut Instruction {
        let mut instructions = self.program.instructions.iter_mut().map(|(_, i)| i);
        instructions.find(|i| matches(i)).unwrap()
    }

    /// Changes the first load of a number.
    fn replace_number(&mut self, from: f64, to: f64) {
        self.replace(Literal::Number(from), Literal::Number(to));
    }

    fn replace(&mut self, from: Literal, to: Literal) {
        let load = self.find(|i| matches!(i, Instruction::Load { value, .. } if *value == from));
        let Instruction::Load { value, .. } = load else {
            unreachable!()
        };
        *value = to;
    }
}

fn captured_script(name: &str) -> String {
    let captures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../captures/2026-12-25");
    std::fs::read_to_string(captures.join(name)).unwrap()
}
