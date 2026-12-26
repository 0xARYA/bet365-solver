//! Opens made-up pages laid out like the site's.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use solver::{Build, HeadersError, PageError, PageLoad, Profile, Request, Session};

const LOADED_MS: u64 = 1_800_000_000_000;

#[test]
fn a_page_says_what_to_download() {
    let sportsbook = PageLoad::read("https://www.site.test/", &sportsbook_page(), "").unwrap();
    assert_eq!(
        sportsbook.script_url(),
        "https://www.site.test/blob/js/sports/abc/7/abc.js"
    );
    assert_eq!(sportsbook.config_url(), "https://www.site.test/config?a=1");
    assert_eq!(sportsbook.stun_server(), Some("stun.site.test:3478"));

    let cookies = "other=1; aps03=ct=36&lng=32";
    let members = PageLoad::read("https://members.site.test/", &members_page(), cookies).unwrap();
    assert_eq!(
        members.script_url(),
        "https://members.site.test/Blob?9%3B32,userplatform,base/1/%7Cmenu/2/SL%7Cabc/4/"
    );
}

#[test]
fn a_casino_page_needs_only_its_script() {
    let html = "<script src=\"/gamingservices/gam-client-ui/a.js\"></script>";
    let page = PageLoad::read("https://casino.site.test/", html, "pstk=1").unwrap();
    let script_url = "https://www.site.test/frd/sitedefencedefaultapi/gomar/gtk2.min.js";
    assert_eq!(page.script_url(), script_url);
    assert_eq!(page.config_url(), script_url);

    let script = "var time = 1800000000;";
    let mut casino = build("casino");
    casino.filler = Some([0, 0]);
    let mut session = page.open(casino, profile(), script).unwrap();

    let page = session.page_mut();
    assert_eq!(page.server_time, Some(1_800_000_000));
    assert!(page.cookies.is_none());
    assert_eq!(
        page.scripts,
        [
            "https://casino.site.test/gamingservices/gam-client-ui/a.js",
            script_url
        ]
    );
    assert!(!token(&mut session, "/members/lp/default.aspx", 0).is_empty());
    assert!(token(&mut session, "/other", 0).is_empty());
}

#[test]
fn a_session_follows_the_user() {
    let page = PageLoad::read("https://www.site.test/", &sportsbook_page(), "").unwrap();
    let page = page.referrer("https://search.test/");
    let mut session = page
        .open(build("sportsbook"), profile(), &config())
        .unwrap();
    assert_eq!(session.page_mut().hash, "#/HO/");

    session.navigate("https://www.site.test/#/IP/B1");
    session.click();
    session.script_loaded("https://cdn.test/a.js");
    session.frame_loaded("https://cdn.test/frame");

    let page = session.page_mut();
    assert_eq!(page.hash, "#/IP/B1");
    assert_eq!(page.clicks, 1);
    assert_eq!(page.scripts, ["https://cdn.test/a.js"]);
    assert_eq!(page.referrer, "https://search.test/");
    let sportsbook = page.sportsbook.as_ref().unwrap();
    assert_eq!(sportsbook.iframes, ["https://cdn.test/frame"]);
}

#[test]
fn the_stun_answer_is_awaited_for_three_seconds() {
    let flags = |session: &mut Session| {
        let sportsbook = session.page_mut().sportsbook.as_ref().unwrap();
        sportsbook.detection_flags
    };
    let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let now_ms = now_ms.as_millis() as u64;
    let content = |after_ms| Request::new("/homepagecontentapi/a").sent_at(now_ms + after_ms);

    let mut session = sportsbook_session();
    session.headers(content(1_000)).unwrap();
    assert_eq!(flags(&mut session), 0);
    session.headers(content(9_000)).unwrap();
    assert_eq!(flags(&mut session), 1 << 6);

    let mut session = sportsbook_session();
    session.stun_answered("2001:db8::1".parse().unwrap());
    session.headers(content(9_000)).unwrap();
    assert_eq!(flags(&mut session), 0);
}

#[test]
fn tabs_of_one_browser_notice_each_other() {
    let mut session = sportsbook_session();
    let mut other = sportsbook_session();
    let mut notice = |other: &Session| {
        session.other_tab_requested(other);
        let sportsbook = session.page_mut().sportsbook.as_ref().unwrap();
        (sportsbook.requests, sportsbook.detection_flags)
    };

    assert_eq!(notice(&other), (1, 1 << 27));
    other.set_cookies("pstk=0123456789ABCDEF0123456789ABCDEF012345");
    assert_eq!(notice(&other), (2, 1 << 27 | 1 << 29));
}

#[test]
fn unusable_pages_are_refused() {
    let read = |html: &str| PageLoad::read("https://www.site.test/", html, "").unwrap_err();

    assert_eq!(read("<title>Blocked</title>"), PageError::NotSupported);
    let without_version = sportsbook_page().replace("\"CW\"", "\"CX\"");
    assert_eq!(read(&without_version), PageError::Missing("CW"));

    let page = PageLoad::read("https://www.site.test/", &sportsbook_page(), "").unwrap();
    let opened = page.open(build("members"), profile(), &config());
    assert_eq!(opened.unwrap_err(), PageError::WrongBuild);
}

#[test]
fn only_requests_the_site_signs_get_headers() {
    let mut session = sportsbook_session();
    let mut names = |url: &str| -> Vec<String> {
        let headers = session.headers(url).unwrap();
        headers.keys().map(ToString::to_string).collect()
    };

    assert_eq!(names("/api"), ["x-request-id", "x-net-sync-term"]);
    assert_eq!(
        names("https://members.site.test/loginapi/lp/login"),
        ["x-net-sync-term"]
    );
    assert!(names("https://elsewhere.test/api").is_empty());
}

#[test]
fn a_session_counts_what_the_page_would() {
    let mut session = sportsbook_session();

    token(&mut session, "/api", 1_000);
    token(&mut session, "/searchapi/a", 2_000);
    token(&mut session, "https://elsewhere.test/api", 3_000);
    let sportsbook = session.page_mut().sportsbook.clone().unwrap();
    assert_eq!(sportsbook.requests, 1);
    assert_eq!(sportsbook.last_request_ms, Some(LOADED_MS + 2_000));

    token(&mut session, "/BetsWebAPI/addbet", 5_000);
    token(&mut session, "/BetsWebAPI/placebet?a", 9_000);
    let sportsbook = session.page_mut().sportsbook.clone().unwrap();
    assert_eq!(sportsbook.requests, 3);
    assert_eq!(sportsbook.bet_build_ms, 4_000);
}

#[test]
fn cookies_are_read_from_the_header() {
    let id = "0123456789ABCDEF0123456789ABCDEF012345";
    let mut session = sportsbook_session();
    let mut read = |header: &str| {
        session.set_cookies(header);
        let cookies = session.page_mut().cookies.clone().unwrap();
        (cookies.session_id, cookies.user_id)
    };

    assert_eq!(
        read(&format!("a=b; pstk={id}; usdi=uqid=U-1&x=2")),
        (id.to_owned(), "U-1".to_owned())
    );
    assert_eq!(read("pstk=short"), ("null".to_owned(), String::new()));
}

#[test]
fn a_malformed_configuration_value_is_reported() {
    let page = PageLoad::read("https://www.site.test/", &sportsbook_page(), "").unwrap();
    let config = config().replace("q80=", "not base64");
    let mut session = page.open(build("sportsbook"), profile(), &config).unwrap();

    assert_eq!(session.headers("/a"), Err(HeadersError::PageValue("sst")));
}

fn token(session: &mut Session, url: &str, after_ms: u64) -> String {
    let request = Request::new(url).sent_at(LOADED_MS + after_ms);
    let headers = session.headers(request).unwrap();
    let token = headers.get("x-net-sync-term");
    token.map_or_else(String::new, |token| token.to_str().unwrap().to_owned())
}

fn sportsbook_session() -> Session {
    let page = PageLoad::read("https://www.site.test/", &sportsbook_page(), "").unwrap();
    page.open(build("sportsbook"), profile(), &config())
        .unwrap()
}

fn sportsbook_page() -> String {
    let settings = json!({ "WebsiteConfig": {
        "SERVER_TIME": 1_800_000_000,
        "BLOB_PATH": "https://www.site.test/blob/",
        "SITE_NAME": "sports",
        "SITE_VERSION": "5",
        "SITE_CONFIG_LOCATION": "/config?a=1",
        "HTTPS_HOST": "https://www.site.test",
        "SSI": "c3R1bi5zaXRlLnRlc3Q=",
        "CW": [{ "V": "7", "M": "abc" }],
    }});
    format!("<script>var ns_weblib_util = {settings}; start();</script>")
}

fn members_page() -> String {
    let manifest = json!({
        "v": "9",
        "m": { "base": { "v": "1" }, "menu": { "v": "2", "f": 3 }, "app": { "v": "3" } },
        "sp": [{ "c": "y", "m": "base" }, { "c": "a", "m": "app" }, { "c": "c", "m": "menu" }],
    });
    let settings = json!({ "WebsiteConfig": {
        "BLOB_LOCATION": "/Blob?9%3B",
        "SITE_CONFIG_LOCATION": "/config",
        "HTTPS_HOST": "https://members.site.test",
        "CWCM": "abc",
        "CWCV": "4",
    }});
    format!(
        "<script>var _websiteManifest = {manifest}; var ns_webconsolelib_util = {settings};</script>"
    )
}

fn config() -> String {
    let config = json!({
        "ns_weblib_util": { "WebsiteConfig": { "SST": "q80=" } },
        "flashvars": { "LOGGED_IN": false, "USER_NAME": "", "CURRENCY_EXCHANGE_RATE": 1.5 },
    });
    config.to_string()
}

fn build(script: &str) -> Build {
    let build = json!({
        "script": script,
        "key": vec![1; 16],
        "prefix": [3, 1, 0, 4],
        "filler": Value::Null,
        "mix_table": vec![7; 64],
        "stamps": [1, 2, 3],
        "window_salt": 4,
    });
    serde_json::from_value(build).unwrap()
}

fn profile() -> Profile {
    Profile {
        user_agent: "Browser".into(),
        timezone: "Europe/London".into(),
        timezone_offset: 0,
        screen_width: 1920,
        screen_height: 1080,
        hardware_concurrency: 8,
        system_colors: HashMap::new(),
        canvas_images: [String::new(), String::new()],
        canvas_unstable: false,
        install_id: 1,
        bsv: None,
        known_accounts: None,
        detection_flags: 0,
        tamper_flags: 0,
        stack_marker: None,
    }
}
