use std::{collections::BTreeMap, path::Path};

use analyzer::Analysis;
use disassembler::{Address, BinaryOp, Instruction, Literal, Program, Register};
use extractor::{Preset, Registers};
use smallvec::smallvec;

use super::{Build, BuildError, shape};

/// The same function in two builds that hand out registers differently, and one that returns
/// another value.
#[test]
fn shape_ignores_register_numbers() {
    let original = shape_of([20, 21, 22, 20]);

    assert_eq!(shape_of([30, 20, 31, 30]), original);
    assert_ne!(shape_of([20, 21, 22, 21]), original);
}

/// `total = 0; do { step = total + 5; total = step } while (total < 5); return total`
fn shape_of([total, step, test, returned]: [Register; 4]) -> String {
    const ONE: Register = 1;
    let load = |into, value: f64| Instruction::Load {
        into,
        value: Literal::Number(value),
    };
    let binary = |op, into, left, right| Instruction::Binary {
        op,
        into,
        left,
        right,
    };

    let instructions = [
        Instruction::CallVm {
            into: 9,
            entry: 2,
            arguments: smallvec![],
        },
        Instruction::Exit,
        load(total, 0.0),
        load(test, 5.0),
        binary(BinaryOp::Add, step, total, ONE),
        Instruction::Move {
            into: total,
            from: step,
        },
        binary(BinaryOp::Less, test, total, ONE),
        Instruction::Branch {
            condition: test,
            when: true,
            target: 4,
        },
        Instruction::Return {
            value: returned,
            shared: smallvec![],
        },
    ];
    let program = Program {
        instructions: (0..).zip(instructions).collect::<Vec<(Address, _)>>(),
    };
    let registers = Registers {
        ip: 0,
        this: 2,
        window: 3,
        presets: BTreeMap::from([(ONE, Preset::Number(1))]),
    };

    let analysis = Analysis::new(&program, &registers).unwrap();
    shape::digest(&analysis, &[], &[]).unwrap()
}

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
fn refuses_a_changed_algorithm() {
    let changes: [fn(&mut Captured); 4] = [
        |script| script.replace_text("uqid", "uid"),
        |script| script.replace_number(6.0, 5.0),
        |script| {
            let shift = script.find(
                |i| matches!(i, Instruction::Binary { op, .. } if *op == BinaryOp::ShiftRight),
            );
            let Instruction::Binary { op, .. } = shift else {
                unreachable!()
            };
            *op = BinaryOp::ShiftRightUnsigned;
        },
        |script| {
            let branch = script.find(|i| matches!(i, Instruction::Branch { .. }));
            let Instruction::Branch { when, .. } = branch else {
                unreachable!()
            };
            *when = !*when;
        },
    ];

    for (number, change) in changes.into_iter().enumerate() {
        let mut casino = Captured::new("gtk2.js");
        change(&mut casino);
        let refused = casino.build();
        assert!(
            matches!(refused, Err(BuildError::AlgorithmChanged { .. })),
            "change {number}"
        );
    }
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

    fn build(&self) -> Result<Build, BuildError> {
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

    fn replace_text(&mut self, from: &str, to: &str) {
        self.replace(Literal::String(from.into()), Literal::String(to.into()));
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
