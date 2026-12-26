use anyhow::Result;

use crate::Pipeline;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    Disassemble,
    Decompile,
    Runnable,
}

impl Command {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "disassemble" => Some(Self::Disassemble),
            "decompile" => Some(Self::Decompile),
            "runnable" => Some(Self::Runnable),
            _ => None,
        }
    }

    pub fn run(self, script: &str) -> Result<String> {
        let pipeline = Pipeline::new(script)?;

        match self {
            Self::Disassemble => Ok(pipeline.program.to_string()),
            Self::Decompile => pipeline.decompiled(),
            Self::Runnable => pipeline.runnable(),
        }
    }
}
