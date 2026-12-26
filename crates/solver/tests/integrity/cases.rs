//! Requests to compare, as both the oracle and the solver read them.

use serde_json::{Value, json};

pub fn casino() -> Vec<Value> {
    let signed_in = json!({
        "/profile/storage/casino/install_id": 1_999_999_999,
        "/profile/storage/casino/bsv": "7",
        "/page/referrer": "https://example.org/a",
        "/page/scripts": [
            "https://www.bet365.com/a.js?v=1",
            "https://www.bet365.com/a.js?v=2",
            "https://unpkg.com/x.js",
            "",
            "https://www.bet365.com/b.js",
        ],
        "/page/cookies": { "session_id": "ABC123", "user_id": "u-42" },
        "/page/user": {
            "name": "zoë",
            "country_id": "197",
            "platform_id": "1",
            "logged_in": true,
            "site_host": "bet365.com",
        },
        "/page/connection_id": "",
        "/page/currency_rate": "1.25",
        "/page/manifest_version": "300",
        "/request/body": "txtUsername=a&txtPassword=b",
        "/request/url": "/members/lp/default.aspx?x=1",
    });
    let skewed_clock = json!({
        "/seed": 2_147_483_000_u32,
        "/page/server_time": 1_798_199_000_u64,
        "/page/user": { "logged_in": false },
        "/profile/storage/casino/install_id": -1,
        "/profile/timezone_offset": -330,
        "/request/body": "",
    });
    let other_host = json!({ "/request/url": "https://members.bet365.com:8443/loginapi/lp/login" });
    let other_host_with_body = json!({
        "/request/url": "https://members.bet365.com/loginapi/lp/login?",
        "/request/body": "a",
    });
    let unsigned_path = json!({ "/request/url": "/defaultapi/sports" });

    [
        json!({}),
        signed_in,
        skewed_clock,
        other_host,
        other_host_with_body,
        unsigned_path,
    ]
    .into_iter()
    .chain(suspicious_visitors())
    .map(with)
    .collect()
}

/// Four clicks on each of some elements.
fn clicked(elements: u32, on_one_spot: bool, tamper_flags: u32) -> Value {
    let clicks = (0..4 * elements).map(|click| {
        let x = if on_one_spot { 7 } else { click };
        json!([format!("button{}", click % elements), x, 5])
    });
    json!({
        "/page/clicked": clicks.collect::<Vec<_>>(),
        "/page/clicks": 4 * elements,
        "/page/tamper_flags": tamper_flags,
    })
}

/// A page the site exempts from most checks.
fn exempt() -> Value {
    json!({ "/page/is_exempt": true, "/page/clicks": 2, "/profile/timezone": "UTC" })
}

/// What every script holds against a visitor, or reports of where they came from.
fn suspicious_visitors() -> Vec<Value> {
    let timezone = |name: &str| json!({ "/profile/timezone": name });
    let exempt = json!({
        "/profile/timezone": "UTC",
        "/page/user": { "country_id": "48", "logged_in": false, "site_host": "bet365.com" },
    });
    let script = |url: &str| json!({ "/page/scripts": ["https://a.example/b.js", url] });
    let referrer = |url: &str| json!({ "/page/referrer": url });

    vec![
        timezone("UTC"),
        timezone("Etc/Unknown"),
        timezone("Europe/Moscow"),
        exempt,
        script("https://a.example/jquery.min.js"),
        script("https://a.example/b.js?jquery"),
        script("https://unpkg.com/jquery.js"),
        script("chrome-extension://fjkmabmdepjfammlpliljpnbhleegehm/a.js"),
        referrer("https://oddsrabbit.example/"),
        referrer("https://betburger.example/"),
        referrer("https://zoot.example/"),
        referrer("https://ads.example/?utm_campaign=C&utm_medium=M&gclid=G"),
        referrer("https://ads.example/?gclid=first&a&gclid=last&utm_medium=x=y"),
        referrer("https://ads.example/?utm_campaign=C&gclid="),
        referrer("https://ads.example/?utm_campaign=C"),
    ]
}

pub fn sportsbook() -> Vec<Value> {
    let page = json!({
        "/page/host": "www.bet365.com",
        "/page/hash": "#/HO/",
        "/page/sst": "q80=",
        "/page/cookies": { "session_id": "ABC123", "user_id": "u-42" },
        "/page/user": {
            "country_id": "197", "platform_id": "1", "logged_in": false,
            "site_host": "www.bet365.com",
        },
        "/page/sportsbook": { "requests": 1 },
        "/request/url": "/sportsbook/services/a?x=1",
    });
    let active = json!({
        "/profile/storage/sportsbook/accounts": 3,
        "/page/clicks": 4,
        "/page/scripts": ["https://www.bet365.com/a.js?v=1", "https://unpkg.com/x.js"],
        "/page/referrer": "https://example.org/a",
        "/page/currency_rate": "1.25",
        "/page/manifest_version": "300",
        "/page/connection_id": "c1",
        "/page/server_time": 1_798_199_000_u64,
        "/page/sportsbook": {
            "requests": 3,
            "iframes": ["https://www.bet365.com/f1.html", "https://ads.example/x"],
        },
        "/request/url": "/pushstateapi/selections?y=2",
    });

    let bet = json!({
        "/request/url": "/placebet?x",
        "/request/now_ms": 1_798_200_008_000_u64,
        "/page/sportsbook": {
            "requests": 2,
            "bet_build_ms": 3000,
            "first_bet_ms": 8000,
            "last_request_ms": 1_798_200_005_000_u64,
            "drive": [
                { "clock": 1_798_200_005_000_u64, "loader": true, "url": "/addbet/x" },
                { "clock": 1_798_200_008_000_u64, "url": "/placebet?x" }
            ]
        },
    });
    let embedding = json!({
        "/page/sportsbook": {
            "requests": 1,
            "iframes": [
                "https://www.bet365.com/f1.html?a=1",
                "https://members.bet365.com/a",
                "https://cdn.example/unpkg.html",
                "https://help.bet365.com/a",
                "https://a.example/promotions",
            ],
        },
    });
    let stun = |answers: &[&str], flags: u32| {
        let bracketed = answers.iter().map(|answer| match answer.contains(':') {
            true => format!("[{answer}]"),
            false => (*answer).to_owned(),
        });
        let addresses = answers.iter().filter(|answer| answer.contains(':'));
        json!({
            "/page/detection_flags": flags,
            "/page/sportsbook": {
                "requests": 2,
                "stun_answers": bracketed.collect::<Vec<_>>(),
                "stun_ended": true,
                "stun_addresses": addresses.collect::<Vec<_>>(),
            },
        })
    };
    // The third and fourth groups hold the time of the server.
    let recent = "2001:db8:6b2e:5ac5:1:2:3:4";
    let also_recent = "2001:db8:6b2e:5ac6:1:2:3:4";
    let old = "2001:db8:6b2c:fb35:1:2:3:4";
    let ahead = "2001:db8:6b2e:76eb:1:2:3:4";
    let stun_unanswered = json!({
        "/request/url": "/homepagecontentapi/a",
        "/page/detection_flags": 1 << 6,
        "/page/sportsbook": { "requests": 1 },
    });
    let uncounted = json!({
        "/request/url": "/searchapi/a",
        "/page/sportsbook": { "requests": 0 },
    });
    let located = |position: Value| {
        json!({
            "/page/user": {
                "country_id": "197", "logged_in": true, "site_host": "www.bet365.com",
            },
            "/page/sportsbook": { "requests": 1, "position": position },
        })
    };
    let position = located(json!({
        "latitude": 51.507_351,
        "longitude": -0.127_758,
        "accuracy": 20.0,
        "altitude": 11.5,
        "altitude_accuracy": 3.25,
        "speed": 0.0,
        "heading": null,
        "timestamp": 1_798_200_001_234_u64,
    }));
    let position_on_the_equator = located(json!({ "latitude": 0.0, "longitude": 0.0 }));
    let safari = json!({
        "/profile/vendor": "Apple Computer, Inc.",
        "/profile/stack_marker": "I",
    });
    let no_pointer = json!({ "/profile/no_pointer": true });
    let in_app = |changes: Value| {
        let app = json!({ "/profile/user_agent": "Mozilla/5.0 (iPhone) Gen6 App" });
        merged(&app, changes)
    };
    let requests_in_a_minute = |url: &str, requests: u32, tamper_flags: u32| {
        json!({
            "/request/url": url,
            "/page/tamper_flags": tamper_flags,
            "/page/sportsbook": { "requests": requests },
        })
    };
    let other_tab = json!({
        "/page/detection_flags": 1 << 27,
        "/page/sportsbook": {
            "requests": 2,
            "other_tabs": ["ABC123"],
        },
    });
    let other_tab_session = json!({
        "/page/detection_flags": 1 << 27 | 1 << 29,
        "/page/sportsbook": {
            "requests": 3,
            "other_tabs": ["ABC123", "other"],
        },
    });
    let zap = json!({
        "/request/url": "/zap/subscribe",
        "/page/connection_id": "CID",
        "/page/sportsbook": {
            "requests": 1,
            "subscribe": "A,B,C",
            "unsubscribe": "X,Y",
            "subscribed_topics": 7,
            "subscriptions": { "con_id": "CID", "subscribe": "A,B,C", "unsubscribe": "X,Y", "topic_count": 7 },
            "drive": [ { "clock": 1_798_200_005_000_u64, "url": "/zap/subscribe" } ]
        },
    });

    let long_batch = |subscribe: usize, unsubscribe: usize| {
        let topics = |count| vec!["TOPIC-1234"; count].join(",");
        let (subscribe, unsubscribe) = (topics(subscribe), topics(unsubscribe));
        json!({
            "/request/url": "/zap/subscribe",
            "/page/connection_id": "CID",
            "/page/sportsbook": {
                "requests": 1,
                "subscribe": subscribe,
                "unsubscribe": unsubscribe,
                "subscriptions": { "con_id": "CID", "subscribe": subscribe, "unsubscribe": unsubscribe },
                "drive": [ { "clock": 1_798_200_005_000_u64, "url": "/zap/subscribe" } ]
            },
        })
    };

    [
        json!({}),
        active,
        bet,
        embedding,
        stun_unanswered,
        stun(&[], 1 << 2),
        stun(&[recent], 0),
        stun(&[recent, also_recent], 0),
        stun(&[old, recent], 0),
        stun(&[old], 1 << 2),
        stun(&[ahead], 1 << 2),
        stun(&["192.0.2.1"], 1 << 11 | 1 << 2),
        stun(&["192.0.2.1", recent], 1 << 11),
        uncounted,
        no_pointer,
        clicked(4, true, 1 << 20),
        clicked(3, true, 0),
        clicked(4, false, 0),
        position,
        position_on_the_equator,
        safari,
        requests_in_a_minute("/a", 240, 0),
        requests_in_a_minute("/a", 241, 1 << 4),
        requests_in_a_minute("/BetsWebAPI/refreshslip", 5, 0),
        requests_in_a_minute("/BetsWebAPI/refreshslip", 6, 1 << 4),
        in_app(json!({ "/profile/timezone": "UTC" })),
        in_app(requests_in_a_minute("/a", 160, 0)),
        in_app(requests_in_a_minute("/a", 161, 1 << 4)),
        in_app(json!({ "/page/is_app": true })),
        merged(
            &json!({ "/page/is_app": true }),
            requests_in_a_minute("/BetsWebAPI/refreshslip", 6, 0),
        ),
        exempt(),
        json!({ "/page/clicks_unhooked": true, "/page/clicks": 4 }),
        other_tab,
        other_tab_session,
        zap,
        long_batch(120, 0),
        long_batch(0, 120),
        long_batch(60, 60),
    ]
    .into_iter()
    .chain(suspicious_visitors())
    .map(|changes| with(merged(&page, changes)))
    .collect()
}

pub fn members() -> Vec<Value> {
    let page = json!({
        "/page/host": "members.bet365.com",
        "/page/sst": "q80=",
        "/page/guid": "6f2c",
        "/page/clicks": 0,
        "/page/cookies": { "session_id": "ABC123", "user_id": "u-42" },
        "/page/user": {
            "name": "Zoe",
            "country_id": "197",
            "platform_id": "1",
            "logged_in": false,
            "site_host": "members.bet365.com",
        },
        "/request/url": "/members/services/a?x=1",
    });
    let returning = json!({
        "/profile/storage/members/accounts": 3,
        "/page/clicks": 2,
        "/page/referrer": "https://example.org/a",
        "/page/scripts": ["https://members.bet365.com/a.js?v=1", "https://unpkg.com/x.js"],
        "/page/currency_rate": "1.25",
        "/page/manifest_version": "300",
        "/page/connection_id": "c1",
        "/page/server_time": 1_798_199_000_u64,
        "/request/body": "a=1&b=2",
    });
    let absolute = json!({ "/request/url": "https://members.bet365.com/Members/A" });
    let automated = json!({ "/profile/tamper_flags": 1 << 16, "/profile/webdriver": true });

    let full_storage = json!({ "/profile/storage/members": { "install_id": -1, "accounts": 0 } });
    let clicked_twice = clicked(2, true, 0);
    let clicked_thrice = clicked(3, true, 1 << 20);

    [
        json!({}),
        returning,
        absolute,
        automated,
        full_storage,
        clicked_twice,
        clicked_thrice,
        clicked(3, false, 0),
        exempt(),
        json!({ "/page/clicks_unhooked": true, "/page/clicks": 2 }),
    ]
    .into_iter()
    .chain(suspicious_visitors())
    .map(|changes| with(merged(&page, changes)))
    .collect()
}

fn merged(page: &Value, changes: Value) -> Value {
    let mut all = page.clone();
    all.as_object_mut()
        .unwrap()
        .extend(changes.as_object().unwrap().clone());
    all
}

/// The minimal case with some values replaced, named by JSON pointer.
pub fn with(changes: Value) -> Value {
    let mut case = json!({
        "seed": 123_456,
        "loaded_ms": 1_798_200_000_000_u64,
        "profile": {
            "user_agent": "Mozilla/5.0 (Windows NT 10.0) Chrome/141.0",
            "timezone": "Europe/London",
            "timezone_offset": 0,
            "screen_width": 1920,
            "screen_height": 1080,
            "hardware_concurrency": 8,
            "system_colors": { "Canvas": "rgb(255, 255, 255)", "LinkText": "rgb(0, 0, 238)" },
            "canvas_images": ["data:image/png;base64,AAAA", "data:image/png;base64,BBBB"],
            "storage": {
                "sportsbook": { "install_id": 99, "accounts": 1 },
                "members": { "install_id": 98, "accounts": 1 },
                "casino": { "install_id": 97 },
            },
        },
        "page": {
            "host": "www.bet365.com",
            "hash": "#/HO/",
            "scripts": [],
            "server_time": 1_798_200_000_u64,
        },
        "request": { "now_ms": 1_798_200_005_000_u64, "url": "/loginapi/lp/login" },
    });

    for (pointer, value) in changes.as_object().unwrap() {
        let (parent, key) = pointer.rsplit_once('/').unwrap();
        case.pointer_mut(parent).unwrap()[key] = value.clone();
    }
    case
}
