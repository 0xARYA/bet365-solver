//! Loop counts come from an independent sweep of the two captured builds;
//! function counts pin the current output.

use std::collections::BTreeSet;

use disassembler::{Address, Instruction, Program, disassemble};

use super::{Block, Statement, Structure, recover};

fn capture(name: &str) -> (Program, Structure) {
    let path = format!(
        "{}/../../captures/2026-12-25/{name}.js",
        env!("CARGO_MANIFEST_DIR")
    );
    let script = std::fs::read_to_string(path).unwrap();
    let program = disassemble(&extractor::extract(&script).unwrap()).unwrap();
    let structure = recover(&program).unwrap();

    (program, structure)
}

fn statements(structure: &Structure) -> Vec<&Statement> {
    fn collect<'a>(block: &'a Block, found: &mut Vec<&'a Statement>) {
        for statement in block {
            found.push(statement);

            for inner in statement.blocks() {
                collect(inner, found);
            }
        }
    }

    let mut found = Vec::new();
    for function in &structure.functions {
        collect(&function.body, &mut found);
    }
    found
}

fn loops(structure: &Structure) -> usize {
    statements(structure)
        .into_iter()
        .filter(|statement| matches!(statement, Statement::Loop { .. }))
        .count()
}

fn kept_addresses(structure: &Structure) -> Vec<Address> {
    statements(structure)
        .into_iter()
        .filter_map(|statement| match statement {
            Statement::Instruction(address, _)
            | Statement::If { address, .. }
            | Statement::Try { address, .. } => Some(*address),
            _ => None,
        })
        .collect()
}

#[test]
#[ignore = "needs captures"]
fn www_build() {
    let (_, structure) = capture("www");

    assert_eq!(structure.functions.len(), 129);
    assert_eq!(loops(&structure), 57);
}

#[test]
#[ignore = "needs captures"]
fn members_build() {
    let (_, structure) = capture("members");

    assert_eq!(structure.functions.len(), 86);
    assert_eq!(loops(&structure), 37);
}

#[test]
#[ignore = "needs captures"]
fn only_jumps_and_region_ends_are_absorbed() {
    for name in ["www", "members"] {
        let (program, structure) = capture(name);

        let kept = kept_addresses(&structure);
        let unique: BTreeSet<Address> = kept.iter().copied().collect();
        assert_eq!(kept.len(), unique.len(), "{name} repeats an instruction");

        for (address, instruction) in &program.instructions {
            let absorbed = matches!(
                instruction,
                Instruction::Jump { .. } | Instruction::EndRegion
            );
            assert_eq!(unique.contains(address), !absorbed, "{name} at {address}");
        }
    }
}
