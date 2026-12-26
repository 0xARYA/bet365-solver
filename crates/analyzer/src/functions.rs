//! Splits a program into the functions it can enter, and tells which registers belong to
//! each of them.
//!
//! A call runs on the caller's live registers and restores them on return, except for those
//! the callee shares. So a register a function writes without sharing is its own, and any
//! other it touches belongs to a function further up the call chain.

use std::ops::Range;

use anyhow::{Context, Result, ensure};
use disassembler::{Address, Instruction, Program, Register};

use crate::paths::Paths;
use crate::register_set::RegisterSet;

/// One function of the program.
pub struct Function {
    /// Indices of its instructions.
    pub body: Range<usize>,
    pub parameters: Vec<Register>,
    /// Positions, in the list of functions, of those it calls or makes closures of.
    pub callees: Vec<usize>,
    /// Registers whose values belong to it.
    pub(crate) own: RegisterSet,
    /// Registers of its callers that it, or a function it calls, uses.
    pub outer: RegisterSet,
    /// Its own registers that a function it calls uses.
    pub(crate) captured: RegisterSet,
    pub(crate) paths: Paths,
    /// For each register it uses, the position of the function it belongs to.
    owners: [Option<u16>; 256],
}

impl Function {
    /// The position of the function a register belongs to, as this one sees it.
    pub fn owner(&self, register: Register) -> Option<usize> {
        self.owners[usize::from(register)].map(usize::from)
    }
}

/// In address order, so the one the program starts in comes first.
pub fn find(program: &Program, special: RegisterSet) -> Result<Vec<Function>> {
    let mut entries = vec![(0, Vec::new())];
    let mut functions = Vec::new();

    let mut next = 0;
    while let Some((entry, parameters)) = entries.get(next).cloned() {
        next += 1;
        let body = entry..end(program, entry)?;
        for (callee, parameters) in calls(program, &body)? {
            match entries.iter().find(|(known, _)| *known == callee) {
                Some((_, known)) => ensure!(
                    *known == parameters,
                    "function {callee} is entered with differing parameters"
                ),
                None => entries.push((callee, parameters)),
            }
        }
        functions.push(claim(program, body, parameters, special)?);
    }

    functions.sort_unstable_by_key(|function| function.body.start);
    connect(program, &mut functions)?;
    settle(&mut functions);
    assign_owners(&mut functions)?;
    Ok(functions)
}

pub fn index_of(program: &Program, address: Address) -> Result<usize> {
    let index = program.index_of(address);
    index.with_context(|| format!("no instruction at {address:#x}"))
}

pub fn position(functions: &[Function], entry: usize) -> Result<usize> {
    let position = functions.binary_search_by_key(&entry, |function| function.body.start);
    position.ok().context("call into the middle of a function")
}

/// A function runs up to its first return or exit that no jump leads past.
fn end(program: &Program, entry: usize) -> Result<usize> {
    let mut furthest = entry;
    for (index, (_, instruction)) in program.instructions.iter().enumerate().skip(entry) {
        match instruction {
            Instruction::Return { .. } | Instruction::Exit if furthest <= index => {
                return Ok(index + 1);
            }
            Instruction::Jump { target } | Instruction::Branch { target, .. } => {
                furthest = furthest.max(index_of(program, *target)?);
            }
            Instruction::Try { resume, .. } => {
                furthest = furthest.max(index_of(program, *resume)?);
            }
            _ => {}
        }
    }
    Ok(program.instructions.len())
}

fn calls(program: &Program, body: &Range<usize>) -> Result<Vec<(usize, Vec<Register>)>> {
    let mut calls = Vec::new();
    for (_, instruction) in &program.instructions[body.clone()] {
        match instruction {
            Instruction::CallVm {
                entry, arguments, ..
            } => {
                let parameters = arguments.iter().map(|binding| binding.parameter);
                calls.push((index_of(program, *entry)?, parameters.collect()));
            }
            Instruction::Closure {
                entry, parameters, ..
            } => calls.push((index_of(program, *entry)?, parameters.to_vec())),
            _ => {}
        }
    }
    Ok(calls)
}

fn claim(
    program: &Program,
    body: Range<usize>,
    parameters: Vec<Register>,
    special: RegisterSet,
) -> Result<Function> {
    let paths = Paths::read(program, &body)?;
    let mut shared = RegisterSet::default();
    let mut written = RegisterSet::default();
    let mut read_first = RegisterSet::default();

    for (_, instruction) in &program.instructions[body.clone()] {
        for register in instruction.read() {
            if !written.contains(register) {
                read_first.insert(register);
            }
        }
        if let Some(register) = instruction.written() {
            ensure!(
                !special.contains(register),
                "r{register} is reserved by the interpreter but written"
            );
            written.insert(register);
        }
        if let Instruction::Return { shared: list, .. } = instruction {
            shared = shared.union(list.iter().copied().collect());
        }
    }

    let given: RegisterSet = parameters.iter().copied().collect();
    let own = if body.start == 0 {
        written.union(shared).union(read_first).without(special)
    } else {
        let own = written.without(shared).union(given);
        ensure!(
            read_first.intersection(own).without(given).is_empty(),
            "function {} reads a register of its caller, then keeps its own copy",
            body.start
        );
        own
    };

    Ok(Function {
        body,
        parameters,
        callees: Vec::new(),
        own,
        outer: shared.union(read_first).without(own).without(special),
        captured: RegisterSet::default(),
        paths,
        owners: [None; 256],
    })
}

fn connect(program: &Program, functions: &mut [Function]) -> Result<()> {
    for at in 0..functions.len() {
        let mut callees = Vec::new();
        for (entry, _) in calls(program, &functions[at].body)? {
            let callee = position(functions, entry)?;
            if !callees.contains(&callee) {
                callees.push(callee);
            }
        }
        functions[at].callees = callees;
    }
    Ok(())
}

/// Passes what each function needs from its callers up the call chain. The function the
/// program starts in owns whatever nobody else claims.
fn settle(functions: &mut [Function]) {
    let mut settled = false;
    while !settled {
        settled = true;
        for at in 0..functions.len() {
            let needed = functions[at]
                .callees
                .iter()
                .fold(RegisterSet::default(), |needed, &callee| {
                    needed.union(functions[callee].outer)
                });

            let function = &mut functions[at];
            if at == 0 {
                function.own = function.own.union(needed);
            }
            let outer = function.outer.union(needed.without(function.own));
            settled &= outer == function.outer;
            function.outer = outer;
            function.captured = needed.intersection(function.own);
        }
    }
}

/// Hands the owner of each register down the call chain, from the first function on.
fn assign_owners(functions: &mut [Function]) -> Result<()> {
    let mut visited = vec![false; functions.len()];
    let mut pending = vec![(0, [None; 256])];

    while let Some((at, inherited)) = pending.pop() {
        let function = &mut functions[at];
        if visited[at] {
            let same = |register: Register| {
                let register = usize::from(register);
                function.owners[register] == inherited[register]
            };
            ensure!(
                function.outer.iter().all(same),
                "function {} uses variables of several callers",
                function.body.start
            );
            continue;
        }

        visited[at] = true;
        function.owners = inherited;
        let position = u16::try_from(at).context("too many functions")?;
        for register in function.own.iter() {
            function.owners[usize::from(register)] = Some(position);
        }
        let owners = function.owners;
        pending.extend(function.callees.iter().map(|&callee| (callee, owners)));
    }
    Ok(())
}
