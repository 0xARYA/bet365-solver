//! Builds the oxc syntax tree, one module per kind of node.

mod declaration;
mod expression;
mod operator;
mod registers;
mod statement;

use std::collections::{BTreeMap, BTreeSet};

use disassembler::Address;
use lifter::{Function, Variable};
use oxc::{
    allocator::{Allocator, ArenaVec},
    ast::{ast::Program, builder::DummyAstBuilder},
    span::{SPAN, SourceType},
};

use crate::{Style, layout::Layout, names};

pub struct Builder<'a> {
    allocator: &'a Allocator,
    ast: DummyAstBuilder<'a>,
    style: Style,
    layout: Layout,
    root: Address,
    parameters: BTreeSet<Variable>,
    signatures: BTreeMap<Address, Vec<Variable>>,
}

impl<'a> Builder<'a> {
    pub fn new(allocator: &'a Allocator, program: &Function, style: Style) -> Self {
        let signatures: BTreeMap<Address, Vec<Variable>> = program
            .walk()
            .into_iter()
            .map(|function| (function.entry, function.parameters.clone()))
            .collect();

        Self {
            allocator,
            ast: DummyAstBuilder::new(allocator),
            style,
            layout: match style {
                Style::Readable => Layout::new(program),
                Style::Runnable => Layout::empty(),
            },
            root: program.entry,
            parameters: signatures.values().flatten().copied().collect(),
            signatures,
        }
    }

    pub fn program(&self, program: &Function) -> Program<'a> {
        Program::new(
            SPAN,
            SourceType::script(),
            "",
            self.list([]),
            None,
            self.list([]),
            self.body(program),
            &self.ast,
        )
    }

    fn name(&self, variable: Variable) -> String {
        let role = if variable.owner == self.root && self.layout.is_shared(variable) {
            names::Role::Global
        } else if self.parameters.contains(&variable) {
            names::Role::Parameter
        } else {
            names::Role::Local
        };
        names::variable(variable, role)
    }

    fn text(&self, text: &str) -> &'a str {
        self.allocator.alloc_str(text)
    }

    fn list<T>(&self, items: impl IntoIterator<Item = T>) -> ArenaVec<'a, T> {
        ArenaVec::from_iter_in(items, &self.allocator)
    }
}
