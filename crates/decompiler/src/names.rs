//! Names carry the register number, so every name can be traced back to the listings.

use disassembler::{Address, offset};
use lifter::Variable;

pub enum Role {
    /// Owned by the program itself, so visible to every function.
    Global,
    Parameter,
    Local,
}

pub fn variable(variable: Variable, role: Role) -> String {
    let prefix = match role {
        Role::Global => "g",
        Role::Parameter => "p",
        Role::Local => "v",
    };
    format!("{prefix}{}", variable.register)
}

pub fn function(entry: Address) -> String {
    format!("f_{}", offset(entry))
}

/// Globals every browser defines, so they need no `window.` in front. The ones the program
/// tests for before using them, like `window.Intl`, keep it.
pub const GLOBALS: [&str; 30] = [
    "Array",
    "CustomEvent",
    "Date",
    "Element",
    "Error",
    "Function",
    "HTMLDocument",
    "HTMLElement",
    "Math",
    "Node",
    "Number",
    "Object",
    "Reflect",
    "RegExp",
    "String",
    "TypeError",
    "URL",
    "atob",
    "btoa",
    "console",
    "decodeURIComponent",
    "document",
    "getComputedStyle",
    "localStorage",
    "location",
    "navigator",
    "parseInt",
    "requestAnimationFrame",
    "screen",
    "setTimeout",
];

/// The binding every `catch` clause receives its error in.
pub const CAUGHT: &str = "error";
