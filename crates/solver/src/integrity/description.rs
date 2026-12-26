//! Field `f`: the page and device. The scripts agree on the order of its fields, and each
//! leaves some of them out.

use super::Context;
use super::payload::KIND;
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
    record.integer("i_u", account_count(context));
    if script == Script::Sportsbook {
        push::write_subscription(&mut record, context);
    }
    write_sources(&mut record, "p", &page.scripts, IGNORED_SCRIPTS);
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

/// The members script fails to recognise the accounts it stored, so it counts the current
/// one again on every load.
fn account_count(context: &Context) -> i64 {
    if context.build.script == Script::Casino {
        return 0;
    }
    let known = context.device.profile().known_accounts.as_deref();
    let known = known.filter(|accounts| !accounts.is_empty());
    1 + known.map_or(0, |accounts| accounts.split(';').count() as i64)
}

fn write_counters(record: &mut Record, context: &Context) {
    let clicks = context.page.clicks.into();

    if context.build.script == Script::Sportsbook {
        let fresh = Sportsbook::default();
        let sportsbook = context.page.sportsbook.as_ref().unwrap_or(&fresh);
        write_sources(record, "q", &sportsbook.iframes, IGNORED_FRAMES);
        record.integer("i_r", sportsbook.requests.max(1).into());
        record.integer("i_tf", sportsbook.first_bet_ms.into());
        record.integer("i_bt", sportsbook.bet_build_ms.into());
        record.integer("i_cl", clicks);
        return;
    }

    // The other scripts never set their request count.
    record.bytes("i_r", &[0; 8]);
    if context.build.script == Script::Members {
        record.integer("i_cl", clicks);
    }
}

fn write_visitor(record: &mut Record, context: &Context) {
    let page = context.page;
    let user_id = page
        .cookies
        .as_ref()
        .map(|cookies| cookies.user_id.as_str());
    let logged_in = page.user.as_ref().is_some_and(|user| user.logged_in);

    record.integer("i_ps", context.device.profile().install_id);
    record.optional_text("uqid", user_id);
    record.text("uv", "");
    record.text("ur", "");
    record.text("ua", &context.device.profile().user_agent);
    record.text("il", if logged_in { "true" } else { "false" });
}

fn write_request(record: &mut Record, context: &Context) {
    record.display("ul", context.reported_url());
    record.optional_text("rf", external_referrer(context.page));
    record.text("d", context.request_host());
    record.text("x", context.mode());
    record.integer("i_z", KIND);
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

/// Each address once, without its query. One that is part of an earlier one counts as seen.
fn write_sources(record: &mut Record, key: &str, sources: &[String], ignored: &[&str]) {
    let mut listed: Vec<&str> = Vec::with_capacity(sources.len());
    for source in sources {
        let ignored = ignored.iter().any(|name| source.contains(name));
        let path = source.split('?').next().unwrap_or_default();
        if path.is_empty() || ignored || listed.iter().any(|earlier| is_part(path, earlier)) {
            continue;
        }
        listed.push(path);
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
