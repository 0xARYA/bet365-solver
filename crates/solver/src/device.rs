use std::{mem, sync::Arc};

use crate::integrity;
use crate::profile::Profile;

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
