//! Compares the reimplementation with the captured scripts running under `oracle.js`.

mod cases;
mod oracle;

use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use solver::{Build, Client, HeadersError, Profile, Request, embedded_server_time};

#[test]
#[ignore = "needs captures"]
fn matches_the_casino_script() {
    assert_matches("gtk2.js", &cases::casino());
}

#[test]
#[ignore = "needs captures"]
fn matches_the_members_script() {
    assert_matches("members.js", &cases::members());
}

#[test]
#[ignore = "needs captures"]
fn matches_the_sportsbook_script() {
    assert_matches("www.js", &cases::sportsbook());
}

/// On a page without a server time the script uses its own, and the caller passes that on.
#[test]
#[ignore = "needs captures"]
fn matches_with_the_embedded_server_time() {
    let (path, script) = capture("gtk2.js");
    let build = Build::from_script(&script).unwrap();
    let on_page = cases::with(json!({ "/page/server_time": null }));
    let passed_on = cases::with(json!({ "/page/server_time": embedded_server_time(&script) }));

    let expected = oracle::tokens(&path, &[on_page]);

    assert!(expected[0].is_some());
    assert_eq!(solve(&build, &passed_on), expected[0]);
}

#[test]
#[ignore = "needs captures"]
fn members_headers_follow_the_page() {
    let (_, script) = capture("members.js");
    let mut client = client(&Build::from_script(&script).unwrap(), &cases::members()[0]);

    let own = client.headers("/a").unwrap();
    assert_eq!(own["x-request-id"], "6f2c");
    assert!(own.contains_key("x-net-sync-term"));

    let foreign = client.headers("https://www.bet365.com/a").unwrap();
    assert!(foreign.is_empty());

    client.state_mut().guid = None;
    let drawn = client.headers("/a").unwrap()["x-request-id"].clone();
    assert_eq!(drawn.len(), 36);
    assert_eq!(client.headers("/a").unwrap()["x-request-id"], drawn);

    client.state_mut().sst = None;
    assert_eq!(client.headers("/a"), Err(HeadersError::PageValue("sst")));
}

#[test]
#[ignore = "needs captures"]
fn profile_capture_reads_what_the_script_reads() {
    let (path, _) = capture("gtk2.js");
    let snippet = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../collect/profile.js");
    // The captured script is the casino's, so `profile.js` reads the casino's storage.
    let case = cases::with(json!({ "/page/host": "casino.bet365.com" }));

    let captured = oracle::evaluate(&path, &snippet, &case);
    let captured: Profile = serde_json::from_str(&captured).unwrap();
    let expected: Profile = read(&case["profile"]);

    assert_eq!(captured.canvas_images, expected.canvas_images);
    let captured_storage = captured.storage.casino;
    assert_eq!(
        captured_storage.install_id,
        expected.storage.casino.install_id
    );
    assert_eq!(captured_storage.accounts, 0);
    assert!(!captured.no_pointer);
    assert_eq!(captured.stack_marker, Some('K'));
    assert_eq!((captured.detection_flags, captured.tamper_flags), (0, 0));
    for (name, value) in &captured.system_colors {
        let expected = expected.system_colors.get(name);
        assert_eq!(value, expected.map_or("rgba(0, 0, 0, 0)", String::as_str));
    }
}

fn assert_matches(name: &str, cases: &[Value]) {
    let (path, script) = capture(name);
    let build = Build::from_script(&script).unwrap();
    let expected = oracle::tokens(&path, cases);

    assert_eq!(expected.len(), cases.len());
    assert!(expected[0].is_some());
    for (case, expected) in cases.iter().zip(expected) {
        assert_eq!(solve(&build, case), expected, "{case:#}");
    }
}

fn capture(name: &str) -> (PathBuf, String) {
    let captures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../captures/2026-12-25");
    let path = captures.join(name);
    let script = std::fs::read_to_string(&path).unwrap();
    (path, script)
}

fn client(build: &Build, case: &Value) -> Client {
    Client::new(
        build.clone(),
        read::<Profile>(&case["profile"]),
        read(&case["page"]),
    )
    .with_seed(read(&case["seed"]))
    .loaded_at(read(&case["loaded_ms"]))
}

fn solve(build: &Build, case: &Value) -> Option<String> {
    let sent = &case["request"];
    let url = sent["url"].as_str().unwrap();
    let mut request = Request::new(url).sent_at(read(&sent["now_ms"]));
    if let Some(body) = sent["body"].as_str() {
        request = request.body(body);
    }

    let headers = client(build, case).headers(request).unwrap();
    let token = headers.get("x-net-sync-term")?;
    Some(token.to_str().unwrap().to_owned())
}

fn read<T: DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).unwrap()
}
