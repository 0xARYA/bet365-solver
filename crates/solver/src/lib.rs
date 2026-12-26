//! Static reimplementation of the request headers the site's scripts compute.
//!
//! The caller downloads pages and sends requests with their own HTTP client. This crate reads
//! what it needs from those downloads and says which headers to add:
//!
//! ```no_run
//! use solver::{Build, Device, PageLoad, Profile, Request};
//!
//! # #[cfg(feature = "read")]
//! # fn run(profile: Profile, html: &str, cookies: &str, get: impl Fn(&str) -> String) -> Result<(), Box<dyn std::error::Error>> {
//! // Once for each device, from the JSON `collect/profile.js` gives:
//! let device = Device::new(profile);
//!
//! // For each page opened, from its address, body and cookies:
//! let page = PageLoad::read("https://www.bet365.com/", html, cookies)?;
//! let config = get(page.config_url());
//! let build = Build::from_script(&get(page.script_url()))?;
//! let mut session = page.open(build, device, &config)?;
//!
//! // Before each request, in the order they are sent:
//! let headers = session.headers("https://www.bet365.com/some/path?x=1")?;
//! let with_body = session.headers(Request::new("/other").body("a=1"))?;
//! # Ok(())
//! # }
//! ```
//!
//! Send every request with [`Device::user_agent`], from the page download on.
//!
//! The script stays the same until its address changes, so keep each [`Build`] by its
//! [`PageLoad::script_url`]. It can be stored with serde. Share builds as `Arc<Build>` and
//! devices as clones of one [`Device`].
//!
//! The `read` feature, on by default, is what `Build::from_script` needs. Turn it off where
//! builds are only loaded, to compile without a JavaScript parser.
//!
//! [`Client`] is the layer below, for callers who track the state of the page themselves.

mod client;
mod cookies;
mod device;
mod error;
mod integrity;
mod page;
mod page_load;
mod profile;
mod request;
mod server_time;
mod session;
mod stun;

#[cfg(feature = "read")]
pub use builds::BuildError;
pub use builds::{Build, Script};
pub use client::Client;
pub use device::Device;
pub use error::{HeadersError, PageError};
pub use page::{Cookies, Page, Sportsbook, User};
pub use page_load::PageLoad;
pub use profile::Profile;
pub use request::Request;
pub use server_time::embedded_server_time;
pub use session::Session;
pub use stun::StunQuery;
