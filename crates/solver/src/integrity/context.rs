use std::fmt::{self, Display, Formatter};

use url::{Position, Url};

use super::Flags;
use crate::device::Device;
use crate::page_state::PageState;
use crate::storage::SiteStorage;
use builds::{Build, Script};

/// Reported in place of a gap when the page's loader has not sent a request yet.
const NO_PREVIOUS_REQUEST: i64 = 1111;

/// Everything one token is computed from.
pub struct Context<'a> {
    pub build: &'a Build,
    pub device: &'a Device,
    pub page: &'a PageState,
    pub seed: u32,
    pub storage: &'a SiteStorage,
    pub loaded_ms: u64,
    pub sent_ms: u64,
    /// From [`seal_start`](super::seal_start), with the flags it was computed for.
    pub seal_start: (Flags, u32),
    /// As the caller wrote it.
    pub raw_url: &'a str,
    pub url: &'a Url,
    pub body: Option<&'a str>,
}

impl Context<'_> {
    /// Name the script gives its collection mode.
    pub fn mode(&self) -> &'static str {
        match self.build.script {
            Script::Casino => "g",
            Script::Members => "u",
            Script::Sportsbook => "s",
        }
    }

    /// The network layer of the members and sportsbook pages passes the address on as written.
    pub fn reported_url(&self) -> impl Display {
        if self.build.script != Script::Casino {
            return Joined(self.raw_url, "", "");
        }
        match self.url.query().filter(|query| !query.is_empty()) {
            Some(query) => Joined(self.url.path(), "?", query),
            None => Joined(self.url.path(), "", ""),
        }
    }

    /// That network layer does not record a host, so the script falls back to the page's.
    pub fn request_host(&self) -> &str {
        if self.build.script != Script::Casino || self.body.is_some() {
            return &self.page.host;
        }
        &self.url[Position::BeforeHost..Position::AfterPort]
    }

    /// The send time on the server's clock.
    pub fn server_ms(&self) -> i64 {
        self.page.server_ms(self.loaded_ms, self.sent_ms)
    }

    pub fn prefix(&self) -> [u8; 4] {
        let [first, second, marker @ ..] = self.build.prefix;
        let [first, second] = match self.page.is_exempt {
            true => self.build.exempt_version,
            false => [first, second],
        };
        [first, second, marker[0], marker[1]]
    }

    /// Set by the script on every request: 1 in the site's own app, 2 elsewhere.
    pub fn kind(&self) -> i64 {
        let is_app = self.build.script == Script::Sportsbook && self.page.is_app;
        if is_app { 1 } else { 2 }
    }

    pub fn flags(&self) -> Flags {
        Flags::new(self.build, self.device.profile(), self.page)
    }

    pub fn seconds_since_load(&self) -> i64 {
        self.seconds_since(self.loaded_ms)
    }

    pub fn seconds_since_request(&self) -> i64 {
        let sportsbook = self.page.sportsbook.as_ref();
        sportsbook
            .and_then(|sportsbook| sportsbook.last_request_ms)
            .map_or(NO_PREVIOUS_REQUEST, |sent_ms| self.seconds_since(sent_ms))
    }

    /// The script flags every request that follows another by a second or more.
    pub fn has_request_gap(&self) -> bool {
        self.build.script == Script::Sportsbook
            && !matches!(self.seconds_since_request(), 0 | NO_PREVIOUS_REQUEST)
    }

    fn seconds_since(&self, earlier_ms: u64) -> i64 {
        (self.sent_ms.saturating_sub(earlier_ms) / 1000) as i64
    }
}

struct Joined<'a>(&'a str, &'a str, &'a str);

impl Display for Joined<'_> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        [self.0, self.1, self.2]
            .iter()
            .try_for_each(|part| formatter.write_str(part))
    }
}
