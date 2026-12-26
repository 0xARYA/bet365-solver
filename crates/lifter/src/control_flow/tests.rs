//! The loop counts come from an independent sweep of the two captured builds.

use disassembler::disassemble;

use super::{Block, Statement, recover};

fn loops(block: &Block) -> usize {
    let nested = |statement: &Statement| statement.blocks().into_iter().map(loops).sum::<usize>();
    let own = |statement: &Statement| usize::from(matches!(statement, Statement::Loop { .. }));

    block
        .iter()
        .map(|statement| own(statement) + nested(statement))
        .sum()
}

#[test]
#[ignore = "needs captures"]
fn every_loop_is_recovered() {
    for (name, expected) in [("www", 57), ("members", 37)] {
        let path = format!(
            "{}/../../captures/2026-12-25/{name}.js",
            env!("CARGO_MANIFEST_DIR")
        );
        let script = std::fs::read_to_string(path).unwrap();
        let program = disassemble(&extractor::extract(&script).unwrap()).unwrap();
        let structure = recover(&program).unwrap();

        let found: usize = structure
            .functions
            .iter()
            .map(|function| loops(&function.body))
            .sum();
        assert_eq!(found, expected, "{name}");
    }
}
