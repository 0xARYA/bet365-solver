use oxc::{allocator::Allocator, parser::Parser, semantic::SemanticBuilder, span::SourceType};

use crate::pipeline;

fn capture(name: &str) -> String {
    pipeline(name).decompiled().unwrap()
}

#[test]
#[ignore = "needs captures"]
fn output_is_valid_and_declares_every_variable() {
    for name in ["www", "members", "gtk2"] {
        let source = capture(name);
        let allocator = Allocator::default();
        let parsed = Parser::new(&allocator, &source, SourceType::script()).parse();
        let checked = SemanticBuilder::new()
            .with_check_syntax_error(true)
            .build(&parsed.program);

        assert!(parsed.diagnostics.is_empty(), "{name} does not parse");
        assert!(checked.diagnostics.is_empty(), "{name} redeclares a name");

        let undeclared = checked
            .semantic
            .scoping()
            .root_unresolved_references()
            .keys()
            .map(ToString::to_string)
            .find(|unresolved| is_generated(unresolved));
        assert_eq!(undeclared, None, "{name}");
    }
}

/// Whether the decompiler made the name up, as opposed to one the browser provides.
fn is_generated(name: &str) -> bool {
    name.starts_with("f_") || name.starts_with(['g', 'v', 'p']) && name[1..].parse::<u8>().is_ok()
}

#[test]
#[ignore = "needs captures"]
fn loops_and_declarations_take_their_usual_form() {
    let source = capture("www");

    assert!(source.contains("for (let v113 = 0; v113 < p111.length; v113++) {"));
    assert!(source.contains("  const v112 = [];"));
    assert!(source.contains("} else if (v152 == \"utm_medium\") {"));
}

#[test]
#[ignore = "needs captures"]
fn literals_replace_built_in_constructors() {
    let source = capture("www");

    assert!(source.contains("{ get: f_0b73b }"));
    assert!(source.contains(r"/(.+?)\(/"));
}

#[test]
#[ignore = "needs captures"]
fn expressions_are_folded_into_source_form() {
    let source = capture("www");

    assert!(source.contains("g58 = (Math.random() * 0x7fffffff) << 0;"));
    assert!(source.contains(r#"dispatchEvent(new CustomEvent("xcft" + p115.detail, v143));"#));
}

#[test]
#[ignore = "needs captures"]
fn split_conditions_are_rejoined() {
    let source = capture("www");

    assert!(source.contains(
        "    window.Locator != undefined &&\n    window.Locator.user != undefined &&\n    \
         window.Locator.user.platformId != undefined\n"
    ));
}

#[test]
#[ignore = "needs captures"]
fn statements_are_grouped_by_what_they_work_on() {
    let source = capture("www");

    assert!(source.contains("  }\n\n  return v112;\n}\n"));
    assert!(source.contains("  }\n\n  const v123 = v118 * 8;"));
    assert!(!source.contains("\n\n\n") && !source.contains("{\n\n"));
}

#[test]
#[ignore = "needs captures"]
fn throws_the_interpreter_discards_are_not_written_as_throws() {
    for name in ["www", "members"] {
        let source = capture(name);

        assert!(source.contains("new Error(\"Loader.load hook"));
        assert!(!source.contains("throw "), "{name} throws");
    }
}

/// The interpreter creates a new function each time, so its own check for an earlier hook
/// never recognises one.
#[test]
#[ignore = "needs captures"]
fn comparing_with_a_new_closure_is_settled() {
    assert!(!capture("www").contains("!== f_"));
}

/// The interpreter copies `g69` back over the result, because an earlier call shared it.
#[test]
#[ignore = "needs captures"]
fn results_the_interpreter_overwrites_are_not_assigned() {
    assert!(!capture("www").contains("g69 = f_11278("));
}

#[test]
#[ignore = "needs captures"]
fn runnable_code_is_valid_and_guards_what_can_fail() {
    for name in ["www", "members", "gtk2"] {
        let source = pipeline(name).runnable().unwrap();
        let allocator = Allocator::default();
        let parsed = Parser::new(&allocator, &source, SourceType::script()).parse();

        assert!(parsed.diagnostics.is_empty(), "{name} does not parse");
        assert!(source.contains("} catch (error) {\n    discard(error);\n  }"));
    }
}
