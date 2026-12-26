use std::fmt;

/// Why a script gave no [`Build`](crate::Build): it is not one of the site's token scripts,
/// or it has changed beyond what is read here.
#[derive(Debug)]
pub struct BuildError(pub(super) anyhow::Error);

impl fmt::Display for BuildError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "cannot read a build from the script: {:#}",
            self.0
        )
    }
}

impl std::error::Error for BuildError {}
