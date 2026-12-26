//! Decides where each function is declared, so that it can see the variables it uses.

use std::collections::BTreeSet;

use analyzer::{Analysis, Function};
use anyhow::{Context, Result, ensure};
use disassembler::{Address, Program, Register};

use crate::tree::Variable;

pub struct Scopes<'a> {
    functions: &'a [Function],
    /// Address of each function.
    entries: Vec<Address>,
    /// Position of the function each one is declared in. The first declares the others.
    parents: Vec<usize>,
}

impl<'a> Scopes<'a> {
    pub fn new(program: &Program, analysis: &'a Analysis) -> Result<Self> {
        let functions = analysis.functions();
        let entry = |function: &Function| program.instructions[function.body.start].0;
        let entries: Vec<Address> = functions.iter().map(entry).collect();

        let parents: Result<Vec<usize>> = functions
            .iter()
            .zip(&entries)
            .map(|(function, entry)| parent(function).with_context(|| format!("{entry:#x}")))
            .collect();

        let scopes = Self {
            functions,
            entries,
            parents: parents?,
        };
        scopes.check_visibility()?;
        Ok(scopes)
    }

    pub fn root(&self) -> Address {
        self.entries[0]
    }

    pub fn parameters(&self, function: Address) -> Result<&'a [Register]> {
        Ok(&self.functions[self.position(function)?].parameters)
    }

    /// The functions declared directly inside `parent`.
    pub fn children(&self, parent: Address) -> Vec<Address> {
        let declared = self.entries.iter().zip(&self.parents).skip(1);
        declared
            .filter(|(_, declarer)| self.entries[**declarer] == parent)
            .map(|(entry, _)| *entry)
            .collect()
    }

    pub fn variable(&self, function: Address, register: Register) -> Result<Variable> {
        let owner = self.functions[self.position(function)?].owner(register);
        let owner = owner.with_context(|| format!("r{register} in {function:#x} has no owner"))?;
        Ok(Variable {
            owner: self.entries[owner],
            register,
        })
    }

    fn position(&self, function: Address) -> Result<usize> {
        let position = self.entries.binary_search(&function);
        position
            .ok()
            .with_context(|| format!("no function at {function:#x}"))
    }

    fn check_visibility(&self) -> Result<()> {
        for (caller, function) in self.functions.iter().enumerate() {
            for &callee in &function.callees {
                ensure!(
                    self.encloses(self.parents[callee], caller),
                    "{:#x} calls {:#x}, which is declared out of its sight",
                    self.entries[caller],
                    self.entries[callee]
                );
            }
        }
        Ok(())
    }

    fn encloses(&self, outer: usize, mut inner: usize) -> bool {
        while inner != outer && inner != 0 {
            inner = self.parents[inner];
        }
        inner == outer
    }
}

/// A function is declared inside the one whose variables it uses.
fn parent(function: &Function) -> Result<usize> {
    let owners = function.outer.iter().filter_map(|r| function.owner(r));
    let owners: BTreeSet<usize> = owners.filter(|owner| *owner != 0).collect();
    ensure!(
        owners.len() <= 1,
        "uses variables of several functions: {owners:?}"
    );
    Ok(owners.into_iter().next().unwrap_or(0))
}
