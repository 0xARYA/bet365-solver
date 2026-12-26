//! The plaintext: these fields identify the session, and field `f` nests the description of
//! the page and device.

use std::fmt::Write;

use super::Context;
use super::description;
use super::hashes::{Fnv1a, Mix};
use super::record::Record;
use crate::profile::Profile;
use builds::{Build, Script};

/// Request property the script stamps into both records.
pub const KIND: i64 = 2;

const ORDINARY_STACK: char = 'K';

pub fn write(payload: &mut Vec<u8>, context: &Context) {
    let profile = context.device.profile();
    let page = context.page;
    let user = page.user.as_ref();
    let cookies = page.cookies.as_ref();
    let body = context.body.filter(|body| !body.is_empty());

    let mut record = Record(payload);
    record.text("a", "1");
    record.integer("b", context.seed.into());
    record.text("c", &page.hash);
    record.integer("d", context.server_ms());
    record.text("e", &profile.user_agent);
    record.integer("p", seal(context).into());
    record.optional_text("g", page.connection_id.as_deref());
    if context.build.script == Script::Sportsbook {
        let marker = profile.stack_marker.unwrap_or(ORDINARY_STACK);
        record.display("h", marker);
        let sportsbook = page.sportsbook.as_ref();
        if let Some(address) = sportsbook.and_then(|sportsbook| sportsbook.stun_address) {
            record.display("i", address);
        }
    }
    record.non_empty_text("j", page.currency_rate.as_deref());
    record.text("k", &page.host);

    record.non_empty_text("n", user.and_then(|user| user.name.as_deref()));
    record.non_empty_text("o", user.and_then(|user| user.country_id.as_deref()));
    record.integer("q", context.detection_flags().into());
    record.integer("r", profile.tamper_flags.into());
    record.optional_text("s", cookies.map(|cookies| cookies.session_id.as_str()));
    record.display("t", profile.timezone_offset);

    record.display("u", context.reported_url());
    record.integer("v", KIND);
    if let Some(body) = body {
        record.integer("w", Fnv1a::of(body).into());
    }
    record.optional_text("x", cookies.map(|cookies| cookies.user_id.as_str()));
    record.non_empty_text("y", profile.bsv.as_deref());
    record.text("z", &profile.timezone);
    record.text("ab", context.mode());

    record.nested("f", |description| description::write(description, context));
    record.integer("aa", context.has_request_gap().into());
}

/// Ties the session fields together, so that none can be changed alone.
fn seal(context: &Context) -> u32 {
    let (build, profile) = (context.build, context.device.profile());
    let detections = context.detection_flags();
    let state = if detections == profile.detection_flags {
        context.seal_start
    } else {
        seal_start(build, profile, detections, context.seed)
    };

    let mut seal = Mix {
        table: &build.mix_table,
        state,
    };
    write!(seal, "{}{KIND}", context.server_ms()).expect("hashing text");
    seal.state
}

/// The part of the seal that stays the same until the page raises a detection.
pub fn seal_start(build: &Build, profile: &Profile, detections: u32, seed: u32) -> u32 {
    let mut seal = Mix {
        table: &build.mix_table,
        state: 0,
    };
    let tampering = profile.tamper_flags;
    let timezone = &profile.timezone;
    write!(seal, "{seed}{tampering}{detections}{timezone}{seed}").expect("hashing text");
    seal.state
}
