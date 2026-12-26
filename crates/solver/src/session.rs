use std::borrow::Cow;
use std::net::{IpAddr, Ipv6Addr};
use std::ops::Range;

use http::HeaderMap;

use crate::clicks::Clicks;
use crate::client::{Client, now_ms};
use crate::error::HeadersError;
use crate::integrity::is_push;
use crate::page_state::{Cookies, PageState, Position, Sportsbook};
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
    /// The browser stopped asking the STUN server without getting an address it could use.
    pub const STUN_FAILED: u32 = 1 << 2;
    /// A logged-out page asked for content before the STUN server had answered.
    pub const NO_STUN_ANSWER: u32 = 1 << 6;
    /// The STUN answer was an ordinary IPv4 address.
    pub const PLAIN_STUN_ANSWER: u32 = 1 << 11;
    pub const OTHER_TAB: u32 = 1 << 27;
    pub const OTHER_TAB_SESSION: u32 = 1 << 29;
}

/// How long the script waits for the STUN server.
const STUN_PATIENCE_MS: u64 = 3_000;
/// How long Chrome keeps asking it.
const STUN_TIMEOUT_MS: u64 = 40_000;

/// Raised in field `r` by more requests in one minute of the clock than these.
const TOO_MANY_REQUESTS: u32 = 1 << 4;
// These three limits are literals in the script's own rate check (the function that buckets
// requests by `getHours`/`getMinutes` and raises `r` bit 4; `f_0b04a` in a decompiled www
// build). They are script-coupled like the key or the tables, but are not read into `Build`:
// the check is only worth hardening if the site retunes it, so re-read them from a new build
// if the rate flag ever appears on an ordinary session. `160` is the limit under the native
// app (` Gen6 `), `240` otherwise, and `5` applies to `refreshslip` requests.
const REQUESTS_A_MINUTE: u32 = 240;
const REQUESTS_A_MINUTE_IN_APP: u32 = 160;
const SLIP_REFRESHES_A_MINUTE: u32 = 5;

/// Raised in field `r` by clicks that a program seems to make.
const AUTOMATED_CLICKS: u32 = 1 << 20;
/// Raised in field `r` by a bet that the app places from outside its betslip.
const BET_OUTSIDE_SLIP: u32 = 1 << 19;
const APP_BETSLIP: &str = "#/BS/";

/// How many seconds old the time in a STUN answer may be.
const STUN_AGE: Range<i64> = -7_199..86_400;

/// One page open in one browser. Ask it for headers just before every request the page
/// makes, in order: it keeps the counts and times that the headers report.
#[derive(Debug, Clone)]
pub struct Session {
    client: Client,
    /// When a selection was last added to the betslip.
    selected_ms: Option<u64>,
    minute: Minute,
    clicks: Clicks,
    /// The script judges the STUN answers once, when the browser stops asking.
    has_judged_stun: bool,
    /// The script starts to note when requests are sent once it has computed a header.
    is_noting_requests: bool,
}

/// Requests sent in one minute of the clock.
#[derive(Debug, Clone, Default)]
struct Minute {
    since_epoch: u64,
    requests: u32,
    slip_refreshes: u32,
}

impl Minute {
    /// Counts a request, and says whether it is one too many.
    fn count(&mut self, sent_ms: u64, refreshes_slip: bool, allowed: u32) -> bool {
        let since_epoch = sent_ms / 60_000;
        if self.since_epoch != since_epoch {
            *self = Self {
                since_epoch,
                ..Self::default()
            };
        }

        self.requests += 1;
        self.slip_refreshes += u32::from(refreshes_slip);
        self.requests > allowed || self.slip_refreshes > SLIP_REFRESHES_A_MINUTE
    }
}

impl Session {
    pub(crate) fn new(client: Client) -> Self {
        Self {
            client,
            selected_ms: None,
            minute: Minute::default(),
            clicks: Clicks::default(),
            has_judged_stun: false,
            is_noting_requests: false,
        }
    }

    /// Headers to add to the request; empty when the site sends it without any. The address
    /// may be absolute or relative to the page.
    ///
    /// Ask for every request the page's own code makes for data, on other hosts too, but not
    /// for images, scripts and the like. For live data, with an address under `/zap/`, first
    /// call [`set_subscription`](Self::set_subscription) first, each time.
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

        // The sportsbook computes a header for every request, even when it then leaves it out.
        let is_sportsbook = self.client.script() == Script::Sportsbook;
        if is_sportsbook {
            self.count(request.url, sent_ms);
        }

        let url = self.client.resolve(&request)?;
        let headers = if self.client.signs(&request, &url)? {
            self.client.signed(&request, &url)
        } else {
            Ok(HeaderMap::new())
        };

        if is_sportsbook && is_push(request.url) {
            self.forget_push();
        }
        headers
    }

    /// The page names a live-data connection only while it computes a header for it.
    fn forget_push(&mut self) {
        self.client.state_mut().connection_id = Some(String::new());

        let sportsbook = self.sportsbook();
        sportsbook.subscribe = None;
        sportsbook.unsubscribe = None;
        sportsbook.subscribed_topics = None;
    }

    /// Call when the site changes its cookies, with the new `Cookie` header.
    pub fn set_cookies(&mut self, header: &str) {
        self.client.state_mut().cookies = Some(Cookies::from_header(header));
    }

    /// Describe the live-data connection before signing its `/zap/` request: the connection
    /// id, the batch it subscribes to and unsubscribes from (`None` for neither), and the
    /// number of topics subscribed afterwards. Reported once, on the next [`headers`] call for
    /// a `/zap/` URL, then forgotten — set it again for the next one.
    ///
    /// [`headers`]: Self::headers
    pub fn set_subscription(
        &mut self,
        connection_id: &str,
        subscribe: Option<&str>,
        unsubscribe: Option<&str>,
        topics: u32,
    ) {
        let page = self.client.state_mut();
        page.connection_id = Some(connection_id.to_owned());
        if let Some(sportsbook) = &mut page.sportsbook {
            sportsbook.subscribe = subscribe.map(str::to_owned);
            sportsbook.unsubscribe = unsubscribe.map(str::to_owned);
            sportsbook.subscribed_topics = Some(topics);
        }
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

    /// Like [`click`](Self::click), with the class name or else the id of the element, and the
    /// `offsetX` and `offsetY` of the click. The site refuses pages on which several elements
    /// are clicked again and again without the mouse moving.
    pub fn click_on(&mut self, element: &str, x: f64, y: f64) {
        self.click();
        self.clicks.add(element, (x, y));

        let script = self.client.script();
        let page = self.client.state_mut();
        if !page.is_exempt && self.clicks.look_automated(script) {
            page.tamper_flags |= AUTOMATED_CLICKS;
        }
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

    /// Call with what [`StunQuery::read`](crate::StunQuery::read) gives. Pass on every answer
    /// before asking for the headers of the next request.
    pub fn stun_answered(&mut self, address: IpAddr) {
        let page = self.client.state_mut();
        if let Some(sportsbook) = &mut page.sportsbook {
            match address {
                IpAddr::V6(address) => sportsbook.stun_addresses.push(address),
                IpAddr::V4(_) => page.detection_flags |= detection::PLAIN_STUN_ANSWER,
            }
        }
    }

    /// Call when the browser would share the visitor's position: they are logged in to the
    /// sportsbook and have given it permission. Ignored on other pages when logged out and in
    /// the app, where the site does not ask. The page asks again every second, so keep it recent.
    pub fn located(&mut self, position: Position) {
        if self.is_logged_in()
            && !self.is_app()
            && let Some(sportsbook) = &mut self.client.state_mut().sportsbook
        {
            sportsbook.position = Some(position);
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

        let is_sportsbook = [&*self, other]
            .iter()
            .all(|session| session.client.script() == Script::Sportsbook);
        if !is_sportsbook || self.is_app() {
            return;
        }

        self.count_request(now_ms(), false);
        let page = self.client.state_mut();
        page.detection_flags |= detection::OTHER_TAB;
        if !is_same_session {
            page.detection_flags |= detection::OTHER_TAB_SESSION;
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
        if !UNCOUNTED.iter().any(|part| url.contains(part)) {
            self.count_request(sent_ms, url.contains("refreshslip"));
        }

        // Live data takes another way out of the page, which the script does not note.
        if self.is_noting_requests && !is_push(url) {
            self.sportsbook().last_request_ms = Some(sent_ms);
        }
        self.is_noting_requests = true;

        self.await_stun(url, sent_ms);
        self.time_bet(&url.to_lowercase(), sent_ms);
    }

    fn count_request(&mut self, sent_ms: u64, refreshes_slip: bool) {
        self.sportsbook().requests += 1;

        let refreshes_slip = refreshes_slip && !self.client.page().is_app;
        let allowed = match self.is_app() {
            true => REQUESTS_A_MINUTE_IN_APP,
            false => REQUESTS_A_MINUTE,
        };
        if self.minute.count(sent_ms, refreshes_slip, allowed) {
            self.client.state_mut().tamper_flags |= TOO_MANY_REQUESTS;
        }
    }

    fn await_stun(&mut self, url: &str, sent_ms: u64) {
        let waited_ms = sent_ms.saturating_sub(self.client.loaded_ms());
        let server_seconds = self.client.server_ms(sent_ms) / 1000;
        let wants_content = !self.is_logged_in() && url.contains("contentapi");

        let addresses = &self.sportsbook().stun_addresses;
        let has_address = !addresses.is_empty();
        let has_recent = addresses
            .iter()
            .any(|address| STUN_AGE.contains(&(server_seconds - stun_time(address))));

        let page = self.client.state_mut();
        let has_answer = has_address || page.detection_flags & detection::PLAIN_STUN_ANSWER != 0;
        if !self.has_judged_stun && (has_answer || waited_ms > STUN_TIMEOUT_MS) {
            self.has_judged_stun = true;
            if !has_recent {
                page.detection_flags |= detection::STUN_FAILED;
            }
        }
        if !has_address && waited_ms > STUN_PATIENCE_MS && wants_content {
            page.detection_flags |= detection::NO_STUN_ANSWER;
        }
    }

    /// `url` in lower case.
    fn time_bet(&mut self, url: &str, sent_ms: u64) {
        let loaded_ms = self.client.loaded_ms();
        let selected_ms = self.selected_ms;

        if url.contains("/placebet?") {
            let sportsbook = self.sportsbook();
            sportsbook.bet_build_ms = selected_ms.map_or(0, |since| elapsed(since, sent_ms));
            if sportsbook.first_bet_ms == 0 {
                sportsbook.first_bet_ms = elapsed(loaded_ms, sent_ms);
            }
        }
        if url.contains("/addbet") || url.contains("/refreshslip") {
            self.selected_ms = Some(sent_ms);
        }

        let page = self.client.page();
        let is_outside_slip = page.hash != APP_BETSLIP && !page.is_exempt;
        if url.contains("placebet?") && self.is_app() && is_outside_slip {
            self.client.state_mut().tamper_flags |= BET_OUTSIDE_SLIP;
        }
    }

    fn is_app(&self) -> bool {
        self.client.device().profile().is_app()
    }

    fn is_logged_in(&self) -> bool {
        let user = self.client.page().user.as_ref();
        user.is_some_and(|user| user.logged_in)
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

/// The time the server put in an address it made up, in seconds.
fn stun_time(address: &Ipv6Addr) -> i64 {
    let [_, _, high, low, ..] = address.segments();
    i64::from(high) << 16 | i64::from(low)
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
            exempt_version: [0; 2],
            filler: None,
            mix_table: [0; 64],
            stamps: [0; 3],
            window_salt: 0,
        };
        let profile: Profile = serde_json::from_str(
            r#"{"user_agent":"","timezone":"","timezone_offset":0,"screen_width":0,
                "screen_height":0,"hardware_concurrency":0,"system_colors":{},
                "canvas_images":["",""]}"#,
        )
        .unwrap();
        Session::new(Client::new(
            build,
            Device::new(profile),
            PageState::new("www.site.test"),
        ))
    }
}
