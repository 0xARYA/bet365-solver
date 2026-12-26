use std::mem;
use std::sync::Arc;

use crate::integrity;
use crate::profile::Profile;
use crate::storage::{SiteStorage, Storage};
use builds::Script;

/// A [`Profile`] made ready for use: its fingerprint is computed once, and the canvas images
/// behind it are dropped. Cloning is cheap, so keep one per profile and share it between
/// [`Client`](crate::Client)s.
#[derive(Debug, Clone)]
pub struct Device(Arc<Prepared>);

#[derive(Debug)]
struct Prepared {
    /// Without the colours and images, which only the fingerprint needs.
    profile: Profile,
    fingerprint: Vec<u8>,
}

impl Device {
    pub fn new(mut profile: Profile) -> Self {
        let fingerprint = integrity::fingerprint(&profile);
        mem::take(&mut profile.system_colors);
        mem::take(&mut profile.canvas_images);

        // A browser that has never visited a part of the site gets an id there, as it would
        // on its first load.
        for site in profile.storage.sites_mut() {
            site.draw_install_id();
        }

        Self(Arc::new(Prepared {
            profile,
            fingerprint,
        }))
    }

    /// Send this as the `User-Agent` of every request. The site compares it with the one in
    /// the token, and answers with an empty body when they differ.
    pub fn user_agent(&self) -> &str {
        &self.0.profile.user_agent
    }

    /// The browser's local storage, with any drawn ids filled in. Save it and put it back in
    /// [`Profile::storage`] to make the same device again; the account counts change only
    /// when the caller updates them after a login.
    pub fn storage(&self) -> &Storage {
        &self.0.profile.storage
    }

    pub(crate) fn site_storage(&self, script: Script) -> &SiteStorage {
        let storage = &self.0.profile.storage;
        match script {
            Script::Sportsbook => &storage.sportsbook,
            Script::Members => &storage.members,
            Script::Casino => &storage.casino,
        }
    }

    pub(crate) fn profile(&self) -> &Profile {
        &self.0.profile
    }

    pub(crate) fn fingerprint(&self) -> &[u8] {
        &self.0.fingerprint
    }
}

impl From<Profile> for Device {
    fn from(profile: Profile) -> Self {
        Self::new(profile)
    }
}
