//! What changes when the site rebuilds one of its token scripts.
//!
//! With the `read` feature, `Build::from_script` reads it out of a new copy.

#[cfg(feature = "read")]
mod read;

use serde::{Deserialize, Serialize};
use serde_big_array::BigArray;

#[cfg(feature = "read")]
pub use read::BuildError;

/// Which of the site's token scripts a build is of. They share the cipher and differ in the
/// fields they send and the requests they apply to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Script {
    /// The standalone script of the casino login page.
    Casino,
    /// The script of the members area.
    Members,
    /// The script of the sportsbook (`www`).
    Sportsbook,
}

/// The values that belong to one build of the script rather than to the algorithm. Read one
/// with `Build::from_script` whenever the script changes, and store it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Build {
    pub script: Script,
    /// AES-128 key of the payload.
    pub key: [u8; 16],
    /// First bytes of the header value.
    pub prefix: [u8; 4],
    /// Replaces the first two bytes on pages that the site exempts from most checks.
    pub exempt_version: [u8; 2],
    /// The two bytes between prefix and counter. `None` when the page supplies them.
    pub filler: Option<[u8; 2]>,
    /// Substitution table of the hash sealing field `p`.
    #[serde(with = "BigArray")]
    pub mix_table: [u32; 64],
    /// Fields `i_vr`, `i_hp` and `i_kl`.
    pub stamps: [u32; 3],
    /// Mixed into field `i_ws`.
    pub window_salt: u32,
}
