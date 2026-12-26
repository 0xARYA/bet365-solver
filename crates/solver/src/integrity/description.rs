//! Field `f`: the page and device. The scripts agree on the order of its fields, and each
//! leaves some of them out.

use super::Context;
use super::push;
use super::record::{Record, push_text};
use crate::page_state::{PageState, Sportsbook};
use builds::Script;

const IGNORED_SCRIPTS: &[&str] = &["ProductCommon", "unpkg", "oobee"];
const IGNORED_FRAMES: &[&str] = &[
    "members.",
    "help.",
    "streamingplayerapi",
    "promotions",
    "imgarena",
    "pulseplayer",
];
const STAMP_WINDOW_MS: u64 = 3 * 24 * 60 * 60 * 1000;

pub fn write(description: &mut Vec<u8>, context: &Context) {
    let script = context.build.script;
    let page = context.page;
    let user = page.user.as_ref();

    let mut record = Record(description);
    // The casino keeps no account list, so its field stays zero.
    let accounts = match script {
        Script::Casino => 0,
        _ => context.storage.accounts,
    };
    record.integer("i_u", accounts.into());
    if script == Script::Sportsbook {
        push::write_subscription(&mut record, context);
    }
    write_sources(&mut record, "p", reported_scripts(page));
    write_counters(&mut record, context);
    write_visitor(&mut record, context);
    write_request(&mut record, context);

    record.non_empty_text("pi", user.and_then(|user| user.platform_id.as_deref()));
    if script == Script::Sportsbook {
        record.integer("i_au", context.seconds_since_request());
        record.integer("i_pl", context.seconds_since_load());
    }
    record.non_empty_text("mv", page.manifest_version.as_deref());

    if script != Script::Members {
        record.0.extend_from_slice(context.device.fingerprint());
    }
    write_stamps(&mut record, context);
    if script == Script::Sportsbook {
        push::write_batch(&mut record, context);
    }
}

fn write_counters(record: &mut Record, context: &Context) {
    let page = context.page;

    if context.build.script == Script::Sportsbook {
        let fresh = Sportsbook::default();
        let sportsbook = page.sportsbook.as_ref().unwrap_or(&fresh);
        write_sources(record, "q", paths(&sportsbook.iframes, IGNORED_FRAMES));
        write_request_count(record, sportsbook.requests);
        record.integer("i_tf", sportsbook.first_bet_ms.into());
        record.integer("i_bt", sportsbook.bet_build_ms.into());
        write_clicks(record, page);
        return;
    }

    // The other scripts never set theirs.
    write_request_count(record, 0);
    if context.build.script == Script::Members {
        write_clicks(record, page);
    }
}

/// The scripts report `i_cl` only once their click handler is installed, which they do when
/// `flashvars.IO` is 0 — not on an exempt page, nor before `flashvars` loads.
fn write_clicks(record: &mut Record, page: &PageState) {
    if !page.is_exempt && !page.clicks_unhooked {
        record.integer("i_cl", page.clicks.into());
    }
}

/// A count that was never set is written as a long zero.
fn write_request_count(record: &mut Record, requests: u32) {
    match requests {
        0 => record.bytes("i_r", &[0; 8]),
        _ => record.integer("i_r", requests.into()),
    }
}

fn write_visitor(record: &mut Record, context: &Context) {
    let page = context.page;
    let user_id = page
        .cookies
        .as_ref()
        .map(|cookies| cookies.user_id.as_str());
    let logged_in = page.user.as_ref().is_some_and(|user| user.logged_in);

    record.integer("i_ps", context.storage.install_id.unwrap_or_default());
    record.optional_text("uqid", user_id);
    record.text("uv", "");
    record.text("ur", "");
    record.text("ua", &context.device.profile().user_agent);
    record.text("il", if logged_in { "true" } else { "false" });
}

fn write_request(record: &mut Record, context: &Context) {
    record.display("ul", context.reported_url());
    record.optional_text("rf", external_referrer(context.page));
    if context.build.script == Script::Sportsbook {
        write_campaign(record, &context.page.referrer);
    }
    record.text("d", context.request_host());
    record.text("x", context.mode());
    record.integer("i_z", context.kind());
}

/// Without a `Locator` the referrer is always reported; with one, only when it can be
/// compared with the site's host and points elsewhere.
fn external_referrer(page: &PageState) -> Option<&str> {
    let referrer = page.referrer.as_str();
    let Some(user) = &page.user else {
        return Some(referrer);
    };
    let host = user.site_host.as_deref().filter(|host| !host.is_empty())?;
    (!referrer.contains(host)).then_some(referrer)
}

/// The advertisement that led here, from the referrer. Reported when it names a Google click.
fn write_campaign(record: &mut Record, referrer: &str) {
    let Some((_, query)) = referrer.split_once('?') else {
        return;
    };
    let value = |name: &str| {
        let pairs = query.split('&').filter_map(|pair| pair.split_once('='));
        let mut values = pairs.filter(|(key, value)| *key == name && !value.contains('='));
        values.next_back().map_or("", |(_, value)| value)
    };

    let click = value("gclid");
    if !click.is_empty() {
        record.text("uc", value("utm_campaign"));
        record.text("um", value("utm_medium"));
        record.text("gc", click);
    }
}

fn write_stamps(record: &mut Record, context: &Context) {
    for (key, stamp) in ["i_vr", "i_hp", "i_kl"]
        .into_iter()
        .zip(context.build.stamps)
    {
        record.integer(key, stamp.into());
    }
    let window = window_stamp(context.loaded_ms, context.build.window_salt);
    record.integer("i_ws", window.into());
}

fn window_stamp(loaded_ms: u64, salt: u32) -> u8 {
    let window = (loaded_ms / STAMP_WINDOW_MS) as u32;
    ((window.rotate_left(5) & 0xffff) ^ (window >> 3) ^ salt) as u8
}

/// The scripts the page is reported to have, which are also searched for betting tools.
pub fn reported_scripts(page: &PageState) -> impl Iterator<Item = &str> {
    paths(&page.scripts, IGNORED_SCRIPTS)
}

/// Addresses without their query.
fn paths<'a>(sources: &'a [String], ignored: &'a [&str]) -> impl Iterator<Item = &'a str> {
    let sources = sources
        .iter()
        .filter(|source| !ignored.iter().any(|name| source.contains(name)));
    let paths = sources.map(|source| source.split('?').next().unwrap_or_default());
    paths.filter(|path| !path.is_empty())
}

/// Each address once. One that is part of an earlier one counts as seen.
fn write_sources<'a>(record: &mut Record, key: &str, paths: impl Iterator<Item = &'a str>) {
    let mut listed: Vec<&str> = Vec::new();
    for path in paths {
        if !listed.iter().any(|earlier| is_part(path, earlier)) {
            listed.push(path);
        }
    }

    if !listed.is_empty() {
        record.nested(key, |bytes| {
            for path in listed {
                push_text(bytes, " ~ ");
                push_text(bytes, path);
            }
        });
    }
}

/// Like `whole.contains(part)`, but quicker for addresses, which are of similar lengths.
fn is_part(part: &str, whole: &str) -> bool {
    let mut windows = whole.as_bytes().windows(part.len());
    windows.any(|window| window == part.as_bytes())
}
