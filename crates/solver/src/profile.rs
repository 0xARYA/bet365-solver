use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// One browser on one device, as the scripts can observe it. Capture it once and reuse it.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Profile {
    pub user_agent: String,
    /// IANA name, such as `Europe/London`.
    pub timezone: String,
    /// `Date.getTimezoneOffset()`: minutes behind UTC.
    pub timezone_offset: i32,
    pub screen_width: u32,
    pub screen_height: u32,
    pub hardware_concurrency: u32,
    /// Computed `background-color` of each CSS system colour, by name. Names left out count
    /// as unsupported by the browser.
    pub system_colors: HashMap<String, String>,
    /// Data URLs of the two fingerprint canvases, in drawing order.
    pub canvas_images: [String; 2],
    /// Set when the first canvas reads back differently the second time.
    #[serde(default)]
    pub canvas_unstable: bool,
    /// The `cf3` entry of local storage, or -1 when storage is unavailable.
    pub install_id: i64,
    /// The `bsv` entry of local storage.
    #[serde(default)]
    pub bsv: Option<String>,
    /// The `cf4` entry of local storage, which the members script adds to on every load.
    #[serde(default)]
    pub known_accounts: Option<String>,
    /// Bits the script's checks raise in field `q`; zero for an ordinary browser.
    #[serde(default)]
    pub detection_flags: u32,
    /// Bits the script's checks raise in field `r`; zero for an ordinary browser.
    #[serde(default)]
    pub tamper_flags: u32,
    /// The sportsbook's `h` field: `I` for Apple/WebKit, `J` for an eval-style call stack,
    /// `K` for an ordinary one. A clean desktop Chrome is `K`.
    #[serde(default)]
    pub stack_marker: Option<char>,
}
