use std::borrow::Cow;
use std::net::IpAddr;

use http::HeaderMap;

use crate::client::{Client, now_ms};
use crate::error::HeadersError;
use crate::page_state::{Cookies, PageState, Sportsbook};
use crate::request::Request;
use builds::Script;

/// Requests the sportsbook's script leaves out of its count.
const UNCOUNTED: [&str; 5] = [
    "betbuilder",
    "searchapi",
    "streamingapi",
    "streamingmonitor",
    "/sports-assets/",
];

/// The one address the sportsbook writes with its host although it is on the page's own.
const WRITTEN_IN_FULL: &str = "/userpreferencesapi/update";

/// Detections the sportsbook's script raises in ordinary use.
mod detection {
    /// A logged-out page asked for content before the STUN server had answered.
    pub const NO_STUN_ANSWER: u32 = 1 << 6;
    /// The STUN answer was an ordinary IPv4 address.
    pub const PLAIN_STUN_ANSWER: u32 = 1 << 11;
    pub const OTHER_TAB: u32 = 1 << 27;
    pub const OTHER_TAB_SESSION: u32 = 1 << 29;
}

/// How long the script waits for the STUN server.
const STUN_PATIENCE_MS: u64 = 3_000;

/// One page open in one browser. Ask it for headers just before every request the page
/// makes, in order: it keeps the counts and times that the headers report.
#[derive(Debug, Clone)]
pub struct Session {
    client: Client,
    /// When a selection was last added to the betslip.
    selected_ms: Option<u64>,
}

impl Session {
    pub(crate) fn new(client: Client) -> Self {
        Self {
            client,
            selected_ms: None,
        }
    }

    /// Headers to add to the request; empty when the site sends it without any. The address
    /// may be absolute or relative to the page.
    pub fn headers<'a>(
        &mut self,
        request: impl Into<Request<'a>>,
    ) -> Result<HeaderMap, HeadersError> {
        let mut request = request.into();
        let sent_ms = *request.sent_ms.get_or_insert_with(now_ms);
        let written = self.as_written(request.url);
        request.url = &written;
        // The casino's page gives its script no way to read the body.
        if self.client.script() == Script::Casino {
            request.body = None;
        }

        let url = self.client.resolve(&request)?;
        if !self.client.signs(&request, &url)? {
            return Ok(HeaderMap::new());
        }
        if self.client.script() != Script::Sportsbook {
            return self.client.signed(&request, &url);
        }

        self.count(request.url, sent_ms);
        let headers = self.client.signed(&request, &url);
        self.sportsbook().last_request_ms = Some(sent_ms);
        headers
    }

    /// Call when the site changes its cookies, with the new `Cookie` header.
    pub fn set_cookies(&mut self, header: &str) {
        self.client.state_mut().cookies = Some(Cookies::from_header(header));
    }

    /// Call when the page's address changes without a page load, as when moving between
    /// sections of the sportsbook.
    pub fn navigate(&mut self, url: &str) {
        let hash = url.find('#').map_or("", |at| &url[at..]);
        self.client.state_mut().hash = hash.to_owned();
    }

    /// Call when the user clicks on the page.
    pub fn click(&mut self) {
        self.client.state_mut().clicks += 1;
    }

    /// Call when the page loads another script. Pages start without the ones loaded later, so
    /// there is nothing to call for a caller that does not load them.
    pub fn script_loaded(&mut self, url: impl Into<String>) {
        self.client.state_mut().scripts.push(url.into());
    }

    /// Call when the page adds a frame.
    pub fn frame_loaded(&mut self, url: impl Into<String>) {
        if let Some(sportsbook) = &mut self.client.state_mut().sportsbook {
            sportsbook.iframes.push(url.into());
        }
    }

    /// Call with what [`StunQuery::read`](crate::StunQuery::read) gives.
    pub fn stun_answered(&mut self, address: IpAddr) {
        if let Some(sportsbook) = &mut self.client.state_mut().sportsbook {
            match address {
                IpAddr::V6(address) => sportsbook.stun_address = Some(address),
                IpAddr::V4(_) => sportsbook.detection_flags |= detection::PLAIN_STUN_ANSWER,
            }
        }
    }

    /// Call when the same browser has the sportsbook open in another tab, after each request
    /// that tab makes. The pages tell each other, and report it.
    pub fn other_tab_requested(&mut self, other: &Session) {
        let session_id = |session: &Session| {
            let cookies = session.client.page().cookies.as_ref();
            cookies.map(|cookies| cookies.session_id.clone())
        };
        let is_same_session = session_id(self) == session_id(other);

        let is_sportsbook = other.client.script() == Script::Sportsbook;
        if let Some(sportsbook) = &mut self.client.state_mut().sportsbook
            && is_sportsbook
        {
            sportsbook.requests += 1;
            sportsbook.detection_flags |= detection::OTHER_TAB;
            if !is_same_session {
                sportsbook.detection_flags |= detection::OTHER_TAB_SESSION;
            }
        }
    }

    /// Everything the page reports about itself, for what the calls above do not cover.
    pub fn state_mut(&mut self) -> &mut PageState {
        self.client.state_mut()
    }

    /// The address as the page's own code would write it, which is what the headers report.
    fn as_written<'a>(&self, url: &'a str) -> Cow<'a, str> {
        let host = &self.client.page().host;
        let short = within_page(host, url);
        if self.client.script() == Script::Sportsbook && short.starts_with(WRITTEN_IN_FULL) {
            return format!("https://{host}{short}").into();
        }
        short.into()
    }

    fn count(&mut self, url: &str, sent_ms: u64) {
        let loaded_ms = self.client.loaded_ms();
        let selected_ms = self.selected_ms;
        let user = self.client.page().user.as_ref();
        let logged_in = user.is_some_and(|user| user.logged_in);
        let lowercase = url.to_lowercase();
        let sportsbook = self.sportsbook();

        if !UNCOUNTED.iter().any(|part| url.contains(part)) {
            sportsbook.requests += 1;
        }

        let waited = sent_ms.saturating_sub(loaded_ms) > STUN_PATIENCE_MS;
        let is_unanswered = sportsbook.stun_address.is_none() && waited;
        if is_unanswered && !logged_in && url.contains("contentapi") {
            sportsbook.detection_flags |= detection::NO_STUN_ANSWER;
        }

        if lowercase.contains("/placebet?") {
            sportsbook.bet_build_ms = selected_ms.map_or(0, |since| elapsed(since, sent_ms));
            if sportsbook.first_bet_ms == 0 {
                sportsbook.first_bet_ms = elapsed(loaded_ms, sent_ms);
            }
        }
        if lowercase.contains("/addbet") || lowercase.contains("/refreshslip") {
            self.selected_ms = Some(sent_ms);
        }
    }

    fn sportsbook(&mut self) -> &mut Sportsbook {
        let page = self.client.state_mut();
        page.sportsbook.get_or_insert_default()
    }
}

/// The address without the page's own host.
fn within_page<'a>(host: &str, url: &'a str) -> &'a str {
    let Some((_, rest)) = url.split_once("://") else {
        return url;
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (url_host, path) = rest.split_at(end);
    if !url_host.eq_ignore_ascii_case(host) {
        return url;
    }
    if path.is_empty() { "/" } else { path }
}

fn elapsed(from_ms: u64, to_ms: u64) -> u32 {
    u32::try_from(to_ms.saturating_sub(from_ms)).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::Device;
    use crate::profile::Profile;
    use builds::Build;

    #[test]
    fn addresses_are_reported_as_the_page_writes_them() {
        let session = sportsbook();
        let written = |url| session.as_written(url).into_owned();

        assert_eq!(written("https://www.site.test/a?b=1"), "/a?b=1");
        assert_eq!(written("https://WWW.site.test"), "/");
        assert_eq!(written("/a"), "/a");
        assert_eq!(written("https://other.test/a"), "https://other.test/a");

        let in_full = "https://www.site.test/userpreferencesapi/update";
        assert_eq!(written(in_full), in_full);
        assert_eq!(written("/userpreferencesapi/update"), in_full);
    }

    fn sportsbook() -> Session {
        let build = Build {
            script: Script::Sportsbook,
            key: [0; 16],
            prefix: [0; 4],
            filler: None,
            mix_table: [0; 64],
            stamps: [0; 3],
            window_salt: 0,
        };
        let profile: Profile = serde_json::from_str(
            r#"{"user_agent":"","timezone":"","timezone_offset":0,"screen_width":0,
                "screen_height":0,"hardware_concurrency":0,"system_colors":{},
                "canvas_images":["",""],"install_id":0}"#,
        )
        .unwrap();
        Session::new(Client::new(
            build,
            Device::new(profile),
            PageState::new("www.site.test"),
        ))
    }
}
