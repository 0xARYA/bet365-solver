//! Puts assignments where they belong: properties into the object literal they fill, and
//! counters next to their loop.

use std::collections::BTreeSet;

use disassembler::Literal;

use crate::tree::{Block, Expression, Function, Statement, Variable};

pub fn arrange(function: &mut Function, captured: &BTreeSet<Variable>) {
    let mut handled = BTreeSet::new();
    collect_handled(&function.body, &mut handled);

    // An error between the old and the new place would show in a `catch` reading the variable.
    let movable = |variable: &Variable| {
        variable.owner == function.entry
            && !captured.contains(variable)
            && !handled.contains(variable)
    };
    block(&mut function.body, &movable);
}

fn collect_handled(block: &Block, handled: &mut BTreeSet<Variable>) {
    for statement in block {
        if let Statement::Try { catch, .. } = statement {
            handled.extend(catch.iter().flat_map(Statement::variables));
        }
        for inner in statement.blocks() {
            collect_handled(inner, handled);
        }
    }
}

fn block(block: &mut Block, movable: &impl Fn(&Variable) -> bool) {
    let mut at = 0;
    while at < block.len() {
        while fill_object(block, at, movable) {}
        delay_counter(block, at, movable);

        for inner in block[at].blocks_mut() {
            self::block(inner, movable);
        }
        at += 1;
    }
}

/// v = { a: 1 }; v.b = 2   =>   v = { a: 1, b: 2 }
fn fill_object(block: &mut Block, at: usize, movable: &impl Fn(&Variable) -> bool) -> bool {
    let [
        Statement::Assign {
            target,
            value: Expression::Object(properties),
        },
        Statement::Store {
            object: Expression::Variable(filled),
            property: Expression::Literal(Literal::String(name)),
            value,
        },
        ..,
    ] = &mut block[at..]
    else {
        return false;
    };

    let is_new = name != "__proto__" && properties.iter().all(|(known, _)| known != name);
    if filled != target || !movable(target) || value.reads_variable(*target) || !is_new {
        return false;
    }

    let value = std::mem::replace(value, Expression::Undefined);
    properties.push((std::mem::take(name), value));
    block.remove(at + 1);
    true
}

/// i = 0; n = a.length; while (i < n)   =>   n = a.length; i = 0; while (i < n)
fn delay_counter(block: &mut Block, at: usize, movable: &impl Fn(&Variable) -> bool) {
    let Statement::Assign { target, value } = &block[at] else {
        return;
    };
    let uninvolved = |statement: &&Statement| {
        matches!(statement, Statement::Assign { value, .. } if value.is_inert())
            && !statement.mentions(*target)
    };
    let passed = block[at + 1..].iter().take_while(uninvolved).count();

    let is_counter = matches!(
        block.get(at + 1 + passed),
        Some(Statement::While { condition, body })
            if condition.reads_variable(*target)
                && matches!(body.last(), Some(Statement::Assign { target: stepped, .. }) if stepped == target)
    );
    if passed > 0 && is_counter && value.is_constant() && movable(target) {
        block[at..=at + passed].rotate_left(1);
    }
}
