//! Builds a JavaScript syntax tree from a lifted program and prints it.

mod ast;
mod format;
mod grouping;
mod layout;
mod names;

use std::fmt::Write;

use anyhow::Result;
use lifter::Function;
use oxc::{
    allocator::Allocator,
    codegen::{Codegen, CodegenOptions, IndentChar},
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Style {
    Readable,
    /// Works on the registers and carries on after errors, exactly like the interpreter.
    Runnable,
}

pub fn decompile(program: &Function, style: Style) -> Result<String> {
    let allocator = Allocator::default();
    let tree = ast::Builder::new(&allocator, program, style).program(program);

    // Tabs would be mistaken for control characters inside strings.
    let options = CodegenOptions {
        indent_char: IndentChar::Space,
        ..CodegenOptions::default()
    };
    let code = render(&Codegen::new().with_options(options).build(&tree).code);

    match style {
        Style::Readable => format::format(&code),
        Style::Runnable => format::format(&format!("{}{code}", include_str!("runtime.js"))),
    }
}

fn render(code: &str) -> String {
    let mut rendered = String::with_capacity(code.len());
    for line in code.lines() {
        // The builder marks the end of a group with an empty statement.
        if line.trim_start() != ";" {
            for character in line.chars() {
                push_visible(&mut rendered, character);
            }
        }
        rendered.push('\n');
    }
    rendered
}

/// The printer leaves control characters inside string literals raw, where they cannot be
/// seen. They occur nowhere else in its output, so each becomes its escape sequence.
fn push_visible(rendered: &mut String, character: char) {
    if character.is_control() {
        write!(rendered, "\\x{:02x}", character as u32).expect("writing to a string");
    } else {
        rendered.push(character);
    }
}
