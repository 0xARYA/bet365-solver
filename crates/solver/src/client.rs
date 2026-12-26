use std::borrow::Cow;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::{Engine, engine::general_purpose::STANDARD};
use http::{HeaderMap, HeaderValue};
use url::Url;

use crate::device::Device;
use crate::error::HeadersError;
use crate::integrity::{self, Flags};
use crate::page_state::PageState;
use crate::request::Request;
use crate::storage::SiteStorage;
use builds::{Build, Script};

/// The sportsbook sends logins to the members host, signed although it is another one.
const LOGIN_PATH: &str = "/loginapi/lp/login";
/// Paths the casino script signs; it leaves every other request alone.
const CASINO_PATHS: [&str; 2] = [LOGIN_PATH, "/members/lp/default.aspx"];

/// One page load in one browser.
#[derive(Debug, Clone)]
pub struct Client {
    build: Arc<Build>,
    device: Device,
    page: PageState,
    storage: SiteStorage,
    seed: u32,
    seal_start: (Flags, u32),
    guid: HeaderValue,
    loaded_ms: u64,
}

impl Client {
    /// Share the build and the device between clients as an `Arc<Build>` and a [`Device`];
    /// a plain `Build` and [`Profile`](crate::Profile) work too.
    pub fn new(build: impl Into<Arc<Build>>, device: impl Into<Device>, page: PageState) -> Self {
        let (build, device) = (build.into(), device.into());
        let seed = rand::random_range(0..0x7fff_ffff);
        Self {
            storage: device.site_storage(build.script).clone(),
            seal_start: seal_start(&build, &device, &page, seed),
            build,
            device,
            page,
            seed,
            guid: random_guid(),
            loaded_ms: now_ms(),
        }
    }

    /// Fixes the number the script draws at load.
    pub fn with_seed(mut self, seed: u32) -> Self {
        self.seed = seed;
        self.seal_start = seal_start(&self.build, &self.device, &self.page, seed);
        self
    }

    /// Fixes the time the script loaded, in milliseconds since the epoch.
    pub fn loaded_at(mut self, loaded_ms: u64) -> Self {
        self.loaded_ms = loaded_ms;
        self
    }

    /// Cookies and the signed-in user change during a page's life.
    pub fn state_mut(&mut self) -> &mut PageState {
        &mut self.page
    }

    /// Headers the page's scripts would add to `request`; empty for requests they leave
    /// alone. Call it just before sending, since the value carries the time.
    pub fn headers<'a>(&self, request: impl Into<Request<'a>>) -> Result<HeaderMap, HeadersError> {
        let request = request.into();
        let url = self.resolve(&request)?;
        if !self.signs(&request, &url)? {
            return Ok(HeaderMap::new());
        }
        self.signed(&request, &url)
    }

    pub(crate) fn resolve(&self, request: &Request) -> Result<Url, HeadersError> {
        Ok(Url::parse(&format!("https://{}", self.page.host))?.join(request.url)?)
    }

    /// Whether the page's scripts add headers to the request. Outside the casino, the page's
    /// network layer signs every request to the site's own host.
    pub(crate) fn signs(&self, request: &Request, url: &Url) -> Result<bool, HeadersError> {
        Ok(match self.build.script {
            Script::Casino => CASINO_PATHS.contains(&url.path()),
            Script::Members => self.is_on_site(request)?,
            Script::Sportsbook => self.is_on_site(request)? || url.path() == LOGIN_PATH,
        })
    }

    /// The headers of a request that the page's scripts add them to.
    pub(crate) fn signed(&self, request: &Request, url: &Url) -> Result<HeaderMap, HeadersError> {
        let mut headers = HeaderMap::new();
        if self.build.script != Script::Casino && self.is_on_site(request)? {
            headers.insert("x-request-id", self.request_id()?);
        }
        headers.insert(integrity::NAME, self.token(request, url)?);
        Ok(headers)
    }

    pub(crate) fn script(&self) -> Script {
        self.build.script
    }

    pub(crate) fn device(&self) -> &Device {
        &self.device
    }

    /// A time on the server's clock.
    pub(crate) fn server_ms(&self, local_ms: u64) -> i64 {
        self.page.server_ms(self.loaded_ms, local_ms)
    }

    pub(crate) fn page(&self) -> &PageState {
        &self.page
    }

    pub(crate) fn loaded_ms(&self) -> u64 {
        self.loaded_ms
    }

    fn is_on_site(&self, request: &Request) -> Result<bool, HeadersError> {
        let user = self.page.user.as_ref();
        let user = user.ok_or(HeadersError::PageValue("user"))?;
        let site_host = user.site_host.as_deref();
        let site_host = site_host.ok_or(HeadersError::PageValue("site_host"))?;
        Ok(is_same_domain(site_host, request.url))
    }

    fn request_id(&self) -> Result<HeaderValue, HeadersError> {
        match &self.page.guid {
            Some(guid) => HeaderValue::from_str(guid).map_err(|_| HeadersError::PageValue("guid")),
            None => Ok(self.guid.clone()),
        }
    }

    fn token(&self, request: &Request, url: &Url) -> Result<HeaderValue, HeadersError> {
        let filler = self.filler()?;
        let context = integrity::Context {
            build: &self.build,
            device: &self.device,
            page: &self.page,
            seed: self.seed,
            seal_start: self.seal_start,
            storage: &self.storage,
            loaded_ms: self.loaded_ms,
            sent_ms: request.sent_ms.unwrap_or_else(now_ms),
            raw_url: request.url,
            url,
            body: request.body,
        };
        let token = integrity::token(&context, &filler);
        Ok(HeaderValue::try_from(token).expect("base64 is a valid header value"))
    }

    fn filler(&self) -> Result<Cow<'_, [u8]>, HeadersError> {
        if let Some(filler) = &self.build.filler {
            return Ok(filler.into());
        }
        let sst = self.page.sst.as_deref();
        sst.and_then(|sst| STANDARD.decode(sst).ok())
            .map(Cow::from)
            .ok_or(HeadersError::PageValue("sst"))
    }
}

fn seal_start(build: &Build, device: &Device, page: &PageState, seed: u32) -> (Flags, u32) {
    let profile = device.profile();
    let flags = Flags::new(build, profile, page);
    let state = integrity::seal_start(build, &profile.timezone, flags, seed);
    (flags, state)
}

/// The page's own comparison: relative addresses match, others need the exact host.
fn is_same_domain(site_host: &str, url: &str) -> bool {
    let Some((_, rest)) = url.split_once("://") else {
        return true;
    };
    let site_host = site_host.split("//").nth(1).unwrap_or(site_host);
    let host = rest.split('/').next().unwrap_or_default();
    host.to_lowercase() == site_host
}

/// 32 random hexadecimal digits in groups of 8, 4, 4, 4 and 12, as the page draws them.
fn random_guid() -> HeaderValue {
    let digits = format!("{:032x}", rand::random::<u128>());
    let groups = [0..8, 8..12, 12..16, 16..20, 20..32];
    let guid = groups.map(|group| &digits[group]).join("-");
    HeaderValue::try_from(guid).expect("digits and dashes are a valid header value")
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}
