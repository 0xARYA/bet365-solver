use std::net::Ipv6Addr;

use serde::{Deserialize, Serialize};

/// The loaded page a request is sent from.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct PageState {
    /// `location.host`.
    pub host: String,
    /// `location.hash`.
    pub hash: String,
    pub referrer: String,
    /// The `src` of every script element.
    pub scripts: Vec<String>,
    /// `WebsiteConfig.SERVER_TIME`: the server's clock, in seconds, when the page loaded.
    /// On pages without one, use [`embedded_server_time`](crate::embedded_server_time).
    /// `None` takes the local clock to agree with the server.
    pub server_time: Option<i64>,
    /// `WebsiteConfig.SST`, in base64. Required by the members script.
    pub sst: Option<String>,
    /// `Locator.Guid`, sent as `X-Request-Id` in the members area. The page draws it at
    /// random when it loads, and so does the [`Client`](crate::Client) when this is `None`.
    pub guid: Option<String>,
    /// Clicks the page has handled so far. Reported by the members and sportsbook scripts.
    pub clicks: u32,
    /// Bits the script raises in field `q` while the page is open, besides those of the
    /// [`Profile`](crate::Profile).
    pub detection_flags: u32,
    /// The same for field `r`.
    pub tamper_flags: u32,
    /// `flashvars.IO` is 1: the site has the script skip most of its checks and say so.
    pub is_exempt: bool,
    /// `flashvars.IO` is anything but 0: the script never installed its click handler, so it
    /// reports no `i_cl`. True only in the brief boot window before `flashvars` is populated;
    /// a loaded page has `IO` 0 and reports clicks.
    pub clicks_unhooked: bool,
    /// The sportsbook runs inside the site's own app: `boot.isAppRequest` is 1.
    pub is_app: bool,
    /// Sportsbook session counters. Required by the sportsbook script.
    pub sportsbook: Option<Sportsbook>,
    pub cookies: Option<Cookies>,
    /// Present once the page has a `Locator`. Required by the members script.
    pub user: Option<User>,
    pub connection_id: Option<String>,
    pub currency_rate: Option<String>,
    pub manifest_version: Option<String>,
}

impl PageState {
    pub fn new(host: impl Into<String>) -> Self {
        Self {
            host: host.into(),
            ..Self::default()
        }
    }

    /// A time on the server's clock.
    pub(crate) fn server_ms(&self, loaded_ms: u64, local_ms: u64) -> i64 {
        let offset = self.server_time.map_or(0, |server_time| {
            1000 * (server_time - (loaded_ms / 1000) as i64)
        });
        local_ms as i64 + offset
    }
}

/// What the sportsbook script counts over a page's life. Start at [`Sportsbook::default`]
/// (a freshly loaded page) and advance it as the page is used.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Sportsbook {
    /// Requests the page has made that the script counts, with the one being sent if it does.
    pub requests: u32,
    /// `src` of each tracked iframe on the page.
    pub iframes: Vec<String>,
    /// Milliseconds from the last add-to-betslip to the following place-bet. Zero until a bet.
    pub bet_build_ms: u32,
    /// Milliseconds from page load to the first place-bet. Zero until a bet.
    pub first_bet_ms: u32,
    /// Clock reading when the page's loader last sent a request, for the seconds-since field.
    /// The loader sends everything but live data, so for its own requests that is now. `None`
    /// until its second request (reported as 1111).
    pub last_request_ms: Option<u64>,
    /// Batch subscribe and unsubscribe topic strings, reported only on a `/zap/` request.
    pub subscribe: Option<String>,
    pub unsubscribe: Option<String>,
    /// The address in each answer to a [`StunQuery`](crate::StunQuery). A browser asks once
    /// for each network it is on.
    pub stun_addresses: Vec<Ipv6Addr>,
    /// Where the browser says the visitor is, once the page has asked it.
    pub position: Option<Position>,
    /// Count of currently subscribed push topics, reported as `i_pc` on a `/zap/` request
    /// when the connection id is known.
    pub subscribed_topics: Option<u32>,
}

/// A `GeolocationPosition`, with its coordinates.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Position {
    pub latitude: f64,
    pub longitude: f64,
    pub accuracy: Option<f64>,
    pub altitude: Option<f64>,
    pub altitude_accuracy: Option<f64>,
    pub speed: Option<f64>,
    pub heading: Option<f64>,
    /// When it was measured, in milliseconds since the epoch.
    pub timestamp: i64,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Cookies {
    pub session_id: String,
    pub user_id: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct User {
    pub name: Option<String>,
    pub country_id: Option<String>,
    pub platform_id: Option<String>,
    pub logged_in: bool,
    /// `Locator.config.domain.host`.
    pub site_host: Option<String>,
}
