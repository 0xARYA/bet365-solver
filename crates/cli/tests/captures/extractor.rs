//! Expected values were read by hand from the two captured builds.

use std::collections::BTreeMap;

use extractor::{BinaryOp, Machine, Op, Preset, Registers};

use crate::pipeline;

fn capture(name: &str) -> Machine {
    pipeline(name).machine
}

#[test]
#[ignore = "needs captures"]
fn www_machine() {
    let machine = capture("www");

    assert_eq!(machine.string_key, 0x60);
    assert_eq!(machine.bytecode.len(), 73_791);
    assert_eq!(
        machine.registers,
        Registers {
            ip: 196,
            this: 184,
            window: 12,
            presets: BTreeMap::from([
                (114, Preset::Number(0)),
                (252, Preset::Number(1)),
                (73, Preset::Undefined),
            ]),
        }
    );

    assert_eq!(machine.opcodes.len(), 39);
    assert_eq!(machine.opcodes[&0x56], Op::String);
    assert_eq!(machine.opcodes[&0x30], Op::Eval);
    assert_eq!(machine.opcodes[&0xba], Op::Return);
    assert_eq!(machine.opcodes[&0x94], Op::JumpIfFalse);
    assert_eq!(machine.opcodes[&0x20], Op::Binary(BinaryOp::Greater));
    assert_eq!(machine.opcodes[&0xb4], Op::Binary(BinaryOp::GreaterEqual));
    assert_eq!(machine.opcodes[&0xd9], Op::New);
}

#[test]
#[ignore = "needs captures"]
fn members_machine() {
    let machine = capture("members");

    assert_eq!(machine.string_key, 0x02);
    assert_eq!(machine.bytecode.len(), 56_583);
    assert_eq!(
        machine.registers,
        Registers {
            ip: 25,
            this: 17,
            window: 11,
            presets: BTreeMap::from([
                (220, Preset::Number(0)),
                (12, Preset::Number(1)),
                (80, Preset::Undefined),
            ]),
        }
    );

    assert_eq!(machine.opcodes.len(), 39);
    assert_eq!(machine.opcodes[&0xd3], Op::String);
    assert_eq!(machine.opcodes[&0x13], Op::Try);
}

#[test]
#[ignore = "needs captures"]
fn builds_share_one_instruction_set() {
    let ops = |machine: Machine| {
        machine
            .opcodes
            .into_values()
            .collect::<std::collections::BTreeSet<_>>()
    };

    assert_eq!(ops(capture("www")), ops(capture("members")));
}
