use serde::{Deserialize, Serialize};

/// What the site's scripts keep in the local storage of a browser. Each part of the site has
/// its own, since storage belongs to one origin. Capture it with `collect/profile.js`, run on
/// each part, and save [`Device::storage`](crate::Device::storage) to keep it between runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Storage {
    pub sportsbook: SiteStorage,
    pub members: SiteStorage,
    pub casino: SiteStorage,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct SiteStorage {
    /// The `cf3` entry: a number the script draws on the first visit, and so does the
    /// [`Device`](crate::Device) when this is `None`. `-1` when the browser stores nothing.
    pub install_id: Option<i64>,
    /// How many accounts the browser has signed in as, from the `cf4` entry, reported as
    /// `i_u`. The scripts store one hash per account and add to it only at a new login, so a
    /// logged-out browser stays at one. Zero before the first visit. The casino keeps none.
    pub accounts: u32,
    /// The `bsv` entry.
    pub bsv: Option<String>,
}

impl Storage {
    pub(crate) fn sites_mut(&mut self) -> [&mut SiteStorage; 3] {
        [&mut self.sportsbook, &mut self.members, &mut self.casino]
    }
}

impl SiteStorage {
    /// Draws the number the script would draw on a first visit, if the browser had none.
    pub(crate) fn draw_install_id(&mut self) {
        self.install_id
            .get_or_insert_with(|| rand::random_range(2..0x7fff_ffff));
    }
}
