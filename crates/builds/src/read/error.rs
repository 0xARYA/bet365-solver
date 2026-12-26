use std::fmt;

/// Why a script gave no [`Build`](crate::Build). Each calls for a different response from
/// whatever watches the site.
#[derive(Debug)]
pub enum BuildError {
    /// The interpreter could not be taken apart: not this script, or a new kind of
    /// obfuscation around it.
    Unreadable(anyhow::Error),
    /// A value could not be found where the algorithm uses it.
    MissingValue(anyhow::Error),
    /// The values were read, but the code around them is not what is implemented here, so
    /// headers made from them would be wrong. `shape` identifies the new code.
    AlgorithmChanged { shape: String },
}

impl fmt::Display for BuildError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(cause) => write!(formatter, "cannot read the script: {cause:#}"),
            Self::MissingValue(cause) => write!(formatter, "cannot find a value: {cause:#}"),
            Self::AlgorithmChanged { shape } => {
                write!(formatter, "the algorithm changed (shape {shape})")
            }
        }
    }
}

impl std::error::Error for BuildError {}
