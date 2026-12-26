//! Requests to compare, as both the oracle and the solver read them.

use serde_json::{Value, json};

pub fn casino() -> Vec<Value> {
    let signed_in = json!({
        "/profile/install_id": 1_999_999_999,
        "/profile/bsv": "7",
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
        "/profile/install_id": -1,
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
    .map(with)
    .into()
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
        "/profile/known_accounts": "123;456",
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
    let stun_answered = json!({
        "/request/url": "/homepagecontentapi/a",
        "/page/sportsbook": {
            "requests": 1,
            "stun_address": "2001:db8:6b2f:5adf:1:2:3:4",
            "stun_answer": "[2001:db8:6b2f:5adf:1:2:3:4]",
        },
    });
    let stun_unanswered = json!({
        "/request/url": "/homepagecontentapi/a",
        "/page/sportsbook": { "requests": 1, "detection_flags": 1 << 6 },
    });
    let stun_answered_plainly = json!({
        "/page/sportsbook": {
            "requests": 1,
            "detection_flags": 1 << 11,
            "stun_answer": "192.0.2.1",
        },
    });
    let other_tab = json!({
        "/page/sportsbook": {
            "requests": 2,
            "detection_flags": 1 << 27,
            "other_tabs": ["ABC123"],
        },
    });
    let other_tab_session = json!({
        "/page/sportsbook": {
            "requests": 3,
            "detection_flags": 1 << 27 | 1 << 29,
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
        stun_answered,
        stun_unanswered,
        stun_answered_plainly,
        other_tab,
        other_tab_session,
        zap,
        long_batch(120, 0),
        long_batch(0, 120),
        long_batch(60, 60),
    ]
    .map(|changes| with(merged(&page, changes)))
    .into()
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
        "/profile/known_accounts": "123;456",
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
    let automated = json!({ "/profile/tamper_flags": 1 << 16 });

    [json!({}), returning, absolute, automated]
        .map(|changes| with(merged(&page, changes)))
        .into()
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
            "install_id": 99,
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
