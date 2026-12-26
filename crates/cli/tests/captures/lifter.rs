use lifter::Function;

use crate::pipeline;

fn capture(name: &str) -> Function {
    pipeline(name).lifted().unwrap()
}

#[test]
#[ignore = "needs captures"]
fn www_build_keeps_every_reachable_function() {
    let program = capture("www");

    assert_eq!(program.walk().len(), 122);
    assert!(program.parameters.is_empty());
}

#[test]
#[ignore = "needs captures"]
fn www_build_nests_the_one_function_that_uses_its_callers_variables() {
    let program = capture("www");
    let nesting: Vec<_> = program
        .functions
        .iter()
        .filter(|function| !function.functions.is_empty())
        .map(|function| (function.entry, function.functions[0].entry))
        .collect();

    assert_eq!(nesting, [(0x6ed2, 0x6da6)]);
}

#[test]
#[ignore = "needs captures"]
fn members_build_keeps_every_reachable_function() {
    assert_eq!(capture("members").walk().len(), 83);
}
