use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::storage::Storage;

/// One browser on one device, as the scripts can observe it. Capture it once and reuse it.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Profile {
    pub user_agent: String,
    /// IANA name, such as `Europe/London`. The site refuses `UTC`, `Etc/Unknown` and
    /// `Europe/Moscow`.
    pub timezone: String,
    /// `Date.getTimezoneOffset()`: minutes behind UTC. Changes with daylight saving time.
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
    /// Set when the browser has nothing to point with: it matches `(pointer: none)`.
    #[serde(default)]
    pub no_pointer: bool,
    /// Left out, the browser is one that never visited the site.
    #[serde(default)]
    pub storage: Storage,
    /// Bits the script's checks raise in field `q`; zero for an ordinary browser. The solver
    /// adds those for the time zone, the page and the session itself.
    #[serde(default)]
    pub detection_flags: u32,
    /// The same for field `r`. The site refuses requests with any of them.
    #[serde(default)]
    pub tamper_flags: u32,
    /// The sportsbook's `h` field: `I` for Apple/WebKit, `J` for an eval-style call stack,
    /// `K` for an ordinary one. A clean desktop Chrome is `K`.
    #[serde(default)]
    pub stack_marker: Option<char>,
}

impl Profile {
    /// Whether this is the site's own app, which has a few checks of its own.
    pub(crate) fn is_app(&self) -> bool {
        self.user_agent.contains(" Gen6 ")
    }
}
