use std::collections::BTreeMap;

use anyhow::{Context, Error, Result, ensure};
use oxc::{
    ast::ast::*,
    ast_visit::{Visit, walk},
};

use crate::{
    classify::classify,
    handler::observe,
    only,
    opcode::Op,
    operand::Operand,
    syntax::{HandlerEntry, Interpreter, byte, handler_entry},
};

pub struct Table {
    pub opcodes: BTreeMap<u8, Op>,
    pub string_key: u8,
}

pub fn read(program: &Program, vm: &Interpreter, name: &str) -> Result<Table> {
    let mut reader = Reader {
        vm,
        name,
        opcodes: BTreeMap::new(),
        string_keys: Vec::new(),
        failure: None,
    };
    reader.visit_program(program);

    if let Some(failure) = reader.failure {
        return Err(failure);
    }

    Ok(Table {
        opcodes: reader.opcodes,
        string_key: only("string key", &reader.string_keys)?,
    })
}

struct Reader<'v> {
    vm: &'v Interpreter,
    name: &'v str,
    opcodes: BTreeMap<u8, Op>,
    string_keys: Vec<u8>,
    failure: Option<Error>,
}

impl Reader<'_> {
    fn add(&mut self, entry: &HandlerEntry) -> Result<()> {
        let opcode = byte(entry.opcode)?;
        let behaviour = observe(self.vm, entry.function)?;
        let op = classify(&behaviour)?;

        let string_key = behaviour.operands.iter().find_map(|operand| match operand {
            Operand::String { key } => Some(*key),
            _ => None,
        });
        self.string_keys.extend(string_key);

        ensure!(self.opcodes.insert(opcode, op).is_none(), "defined twice");
        Ok(())
    }
}

impl<'a> Visit<'a> for Reader<'_> {
    fn visit_assignment_expression(&mut self, assignment: &AssignmentExpression<'a>) {
        if let Some(entry) = handler_entry(assignment)
            && entry.table == self.name
            && let Err(error) = self
                .add(&entry)
                .with_context(|| format!("handler {}", entry.opcode))
        {
            self.failure.get_or_insert(error);
        }

        walk::walk_assignment_expression(self, assignment);
    }
}
