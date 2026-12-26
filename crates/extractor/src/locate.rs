use std::collections::HashMap;

use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use oxc::{
    ast::ast::*,
    ast_visit::{Visit, walk},
};

use crate::syntax::{Interpreter, byte, fetch, handler_entry};

pub struct Located {
    pub interpreter: Interpreter,
    pub handler_table: String,
    pub bytecode: Vec<u8>,
}

/// Finds the interpreter inside a script that may bundle unrelated code around it.
pub fn locate(program: &Program) -> Result<Located> {
    let mut survey = Survey::default();
    survey.visit_program(program);

    let (bytecode, registers, ip) =
        most_common(survey.fetches).context("no instruction fetch found")?;
    let handler_table = most_common(survey.tables).context("no handler table found")?;

    ensure!(!survey.longest_base64.is_empty(), "no bytecode found");
    let bytecode_bytes = STANDARD
        .decode(&survey.longest_base64)
        .context("the bytecode is not base64")?;

    Ok(Located {
        interpreter: Interpreter {
            registers,
            bytecode,
            ip,
        },
        handler_table,
        bytecode: bytecode_bytes,
    })
}

#[derive(Default)]
struct Survey {
    fetches: HashMap<(String, String, u8), usize>,
    tables: HashMap<String, usize>,
    longest_base64: String,
}

impl<'a> Visit<'a> for Survey {
    fn visit_expression(&mut self, expression: &Expression<'a>) {
        if let Some(fetch) = fetch(expression)
            && let Ok(ip) = byte(fetch.ip)
        {
            let key = (fetch.bytecode.to_owned(), fetch.registers.to_owned(), ip);
            *self.fetches.entry(key).or_default() += 1;
        }

        walk::walk_expression(self, expression);
    }

    fn visit_assignment_expression(&mut self, assignment: &AssignmentExpression<'a>) {
        if let Some(entry) = handler_entry(assignment) {
            *self.tables.entry(entry.table.to_owned()).or_default() += 1;
        }

        walk::walk_assignment_expression(self, assignment);
    }

    fn visit_string_literal(&mut self, literal: &StringLiteral<'a>) {
        let Some(value) = literal.value.as_str() else {
            return;
        };

        if value.len() > self.longest_base64.len() && is_base64(value) {
            self.longest_base64 = value.to_owned();
        }
    }
}

fn most_common<K>(counts: HashMap<K, usize>) -> Option<K> {
    counts
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(key, _)| key)
}

fn is_base64(text: &str) -> bool {
    text.bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'='))
}
