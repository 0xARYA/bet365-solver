//! Expected counts come from an independent sweep of the two captured builds.

use disassembler::{Instruction, Program};

use crate::pipeline;

fn capture(name: &str) -> Program {
    pipeline(name).program
}

fn count(program: &Program, matches: impl Fn(&Instruction) -> bool) -> usize {
    program
        .instructions
        .iter()
        .filter(|(_, instruction)| matches(instruction))
        .count()
}

#[test]
#[ignore = "needs captures"]
fn www_build() {
    let program = capture("www");

    assert_eq!(program.instructions.len(), 7_496);
    assert_eq!(program.targets().count(), 1_397);
    assert_eq!(
        count(&program, |i| matches!(i, Instruction::CallVm { .. })),
        496
    );
    assert_eq!(
        count(&program, |i| matches!(i, Instruction::Try { .. })),
        46
    );
    assert_eq!(
        count(&program, |i| matches!(i, Instruction::EndRegion)),
        138
    );
    assert_eq!(
        count(&program, |i| matches!(i, Instruction::Eval { .. })),
        0
    );
}

#[test]
#[ignore = "needs captures"]
fn members_build() {
    let program = capture("members");

    assert_eq!(program.instructions.len(), 5_129);
    assert_eq!(program.targets().count(), 1_017);
    assert_eq!(
        count(&program, |i| matches!(i, Instruction::Try { .. })),
        37
    );
}

#[test]
#[ignore = "needs captures"]
fn listing_starts_with_the_date_lookup() {
    let listing = capture("www").to_string();
    let opening: Vec<&str> = listing.lines().skip(6).take(3).map(str::trim).collect();

    assert_eq!(
        opening,
        [
            "00015  load    r13, \"Date\"",
            "0001d  get     r11, r12[r13]",
            "00021  new     r10, r11, []"
        ]
    );
}
