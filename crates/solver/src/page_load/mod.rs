//! Reads everything a session needs from what the browser downloads anyway.

mod addresses;
mod settings;

use std::sync::Arc;

use builds::{Build, Script};
use serde_json::Value;
use url::{Position, Url};

use addresses::{Manifest, join, members_script, script_addresses, sportsbook_script, stun_server};
use settings::{Config, Settings, embedded, required, text, website_config};

use crate::client::Client;
use crate::cookies::cookie;
use crate::device::Device;
use crate::error::PageError;
use crate::page::{Cookies, Page, Sportsbook, User};
use crate::server_time::embedded_server_time;
use crate::session::Session;

/// Hash the sportsbook moves to when it is opened without one.
const SPORTSBOOK_HOME: &str = "#/HO/";
const DEFAULT_LANGUAGE: &str = "1";
/// Only the casino's pages are built from here.
const CASINO_ASSETS: &str = "/gamingservices/gam-client-ui";
const CASINO_SCRIPT: &str = "/frd/sitedefencedefaultapi/gomar/gtk2.min.js";

/// A page that has been downloaded but still needs its configuration and script.
///
/// The addresses of both change with the site's versions, so take them from here each time.
/// The script only changes when [`script_url`](Self::script_url) does.
#[derive(Debug, Clone)]
pub struct PageLoad {
    script: Script,
    script_url: Url,
    config_url: Url,
    stun_server: Option<String>,
    /// What is known before the configuration arrives.
    page: Page,
}

impl PageLoad {
    /// `cookies` is the `Cookie` header the browser would send next, including what this
    /// page has just set.
    pub fn read(url: &str, html: &str, cookies: &str) -> Result<Self, PageError> {
        let url = Url::parse(url).map_err(|_| PageError::Missing("url"))?;

        let mut load = if let Some(settings) = website_config(html, "ns_weblib_util = ") {
            Self::sportsbook(&url, &settings)?
        } else if let Some(settings) = website_config(html, "ns_webconsolelib_util = ") {
            let manifest = embedded(html, "_websiteManifest = ");
            let manifest = manifest.ok_or(PageError::Missing("_websiteManifest"))?;
            let language = cookie(cookies, "aps03", Some("lng")).unwrap_or(DEFAULT_LANGUAGE);
            Self::members(&url, &settings, manifest, language)?
        } else if html.contains(CASINO_ASSETS) {
            Self::casino(&url, html)?
        } else {
            return Err(PageError::NotSupported);
        };

        load.page.host = url[Position::BeforeHost..Position::AfterPort].to_owned();
        if let Some(fragment) = url.fragment() {
            load.page.hash = format!("#{fragment}");
        }
        // The casino's page gives its script no way to read them.
        if load.script != Script::Casino {
            load.page.cookies = Some(Cookies::from_header(cookies));
        }
        Ok(load)
    }

    fn sportsbook(url: &Url, settings: &Settings) -> Result<Self, PageError> {
        Ok(Self {
            script: Script::Sportsbook,
            script_url: join(url, &sportsbook_script(settings)?)?,
            config_url: join(url, &required(settings, "SITE_CONFIG_LOCATION")?)?,
            stun_server: stun_server(settings),
            page: Page {
                hash: SPORTSBOOK_HOME.to_owned(),
                manifest_version: text(settings, "SITE_VERSION"),
                sportsbook: Some(Sportsbook::default()),
                ..connected_page(settings)?
            },
        })
    }

    fn members(
        url: &Url,
        settings: &Settings,
        manifest: Manifest,
        language: &str,
    ) -> Result<Self, PageError> {
        Ok(Self {
            script: Script::Members,
            script_url: join(url, &members_script(settings, &manifest, language)?)?,
            config_url: join(url, &required(settings, "SITE_CONFIG_LOCATION")?)?,
            stun_server: None,
            page: Page {
                manifest_version: Some(manifest.version),
                ..connected_page(settings)?
            },
        })
    }

    /// The casino has no configuration. All its script needs is the clock written into it at
    /// download, so the script stands in for one.
    fn casino(url: &Url, html: &str) -> Result<Self, PageError> {
        let host = url.host_str().unwrap_or_default();
        let (_, domain) = host.split_once('.').ok_or(PageError::Missing("url"))?;
        let script_url = join(url, &format!("https://www.{domain}{CASINO_SCRIPT}"))?;

        let mut scripts = script_addresses(url, html);
        scripts.push(script_url.to_string());
        Ok(Self {
            script: Script::Casino,
            config_url: script_url.clone(),
            script_url,
            stun_server: None,
            page: Page {
                scripts,
                ..Page::default()
            },
        })
    }

    /// The page the browser came from. Leave it out when the address was opened directly.
    pub fn referrer(mut self, url: impl Into<String>) -> Self {
        self.page.referrer = url.into();
        self
    }

    /// The script to give to [`Build::from_script`].
    pub fn script_url(&self) -> &str {
        self.script_url.as_str()
    }

    /// The configuration to give to [`open`](Self::open). Download it for every page load.
    pub fn config_url(&self) -> &str {
        self.config_url.as_str()
    }

    /// Host and port to send a [`StunQuery`](crate::StunQuery) to, on the pages that do.
    pub fn stun_server(&self) -> Option<&str> {
        self.stun_server.as_deref()
    }

    /// Starts the session. `config` is the body of the response from
    /// [`config_url`](Self::config_url).
    pub fn open(
        mut self,
        build: impl Into<Arc<Build>>,
        device: impl Into<Device>,
        config: &str,
    ) -> Result<Session, PageError> {
        let build = build.into();
        if build.script != self.script {
            return Err(PageError::WrongBuild);
        }

        if self.script == Script::Casino {
            let server_time = embedded_server_time(config);
            self.page.server_time = Some(server_time.ok_or(PageError::Missing("server time"))?);
        } else {
            self.configure(config)?;
        }
        Ok(Session::new(Client::new(build, device, self.page)))
    }

    fn configure(&mut self, config: &str) -> Result<(), PageError> {
        let config: Config =
            serde_json::from_str(config).map_err(|_| PageError::Missing("configuration"))?;
        let settings = config.website.settings;
        let visitor = config.visitor;

        self.page.sst = Some(required(&settings, "SST")?);
        self.page.currency_rate = text(&visitor, "CURRENCY_EXCHANGE_RATE");

        let user = self.page.user.get_or_insert_default();
        user.name = text(&visitor, "USER_NAME");
        user.country_id = text(&visitor, "REGISTERED_COUNTRY_CODE");
        user.logged_in = visitor.get("LOGGED_IN") == Some(&Value::Bool(true));
        // The sportsbook's token leaves the platform out.
        if self.script == Script::Members {
            user.platform_id = text(&settings, "PLATFORM_ID");
        }
        Ok(())
    }
}

/// A page with the site's network layer, as the sportsbook and the members area have.
fn connected_page(settings: &Settings) -> Result<Page, PageError> {
    Ok(Page {
        server_time: settings.get("SERVER_TIME").and_then(Value::as_i64),
        // The connection exists from the start, without an id.
        connection_id: Some(String::new()),
        user: Some(User {
            site_host: Some(required(settings, "HTTPS_HOST")?),
            ..User::default()
        }),
        ..Page::default()
    })
}
