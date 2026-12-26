//! The plaintext: these fields identify the session, and field `f` nests the description of
//! the page and device.

use std::fmt::Write;

use super::description;
use super::hashes::{Fnv1a, Mix};
use super::record::Record;
use super::{Context, Flags};
use crate::page_state::{PageState, Position};
use builds::{Build, Script};

const ORDINARY_STACK: char = 'K';

pub fn write(payload: &mut Vec<u8>, context: &Context) {
    let profile = context.device.profile();
    let page = context.page;
    let user = page.user.as_ref();
    let cookies = page.cookies.as_ref();
    let body = context.body.filter(|body| !body.is_empty());
    let flags = context.flags();

    let mut record = Record(payload);
    record.text("a", "1");
    record.integer("b", context.seed.into());
    record.text("c", &page.hash);
    record.integer("d", context.server_ms());
    record.text("e", &profile.user_agent);
    record.integer("p", seal(context, flags).into());
    record.optional_text("g", page.connection_id.as_deref());
    if context.build.script == Script::Sportsbook {
        let marker = profile.stack_marker.unwrap_or(ORDINARY_STACK);
        record.display("h", marker);
        let sportsbook = page.sportsbook.as_ref();
        let addresses = sportsbook.map_or(&[][..], |sportsbook| &sportsbook.stun_addresses);
        let addresses: Vec<String> = addresses.iter().map(ToString::to_string).collect();
        record.non_empty_text("i", Some(&addresses.join(",")));
    }
    record.non_empty_text("j", page.currency_rate.as_deref());
    record.text("k", &page.host);
    write_position(&mut record, page);

    record.non_empty_text("n", user.and_then(|user| user.name.as_deref()));
    record.non_empty_text("o", user.and_then(|user| user.country_id.as_deref()));
    record.integer("q", flags.detections.into());
    record.integer("r", flags.tampering.into());
    record.optional_text("s", cookies.map(|cookies| cookies.session_id.as_str()));
    record.display("t", profile.timezone_offset);

    record.display("u", context.reported_url());
    record.integer("v", context.kind());
    if let Some(body) = body {
        record.integer("w", Fnv1a::of(body).into());
    }
    record.optional_text("x", cookies.map(|cookies| cookies.user_id.as_str()));
    record.non_empty_text("y", context.storage.bsv.as_deref());
    record.text("z", &profile.timezone);
    record.text("ab", context.mode());

    record.nested("f", |description| description::write(description, context));
    record.integer("aa", context.has_request_gap().into());
}

/// Where the visitor is, which only the sportsbook asks for.
fn write_position(record: &mut Record, page: &PageState) {
    let sportsbook = page.sportsbook.as_ref();
    let Some(position) = sportsbook.and_then(|sportsbook| sportsbook.position.as_ref()) else {
        return;
    };

    // The script takes a zero for a missing value, and puts a place in Iceland there.
    let latitude = reported(Some(position.latitude)).unwrap_or(66.3115939);
    let longitude = reported(Some(position.longitude)).unwrap_or(-22.6278785);
    record.display("l", format_args!("{latitude}~{longitude}"));

    let [accuracy, altitude, altitude_accuracy, speed, heading] = details(position);
    record.display(
        "m",
        format_args!(
            "{latitude}~{longitude}~{accuracy}~{altitude}~{altitude_accuracy}~{speed}~{heading}"
        ),
    );
    if position.timestamp > 0 {
        record.integer("gt", position.timestamp);
    }
}

fn details(position: &Position) -> [String; 5] {
    [
        position.accuracy,
        position.altitude,
        position.altitude_accuracy,
        position.speed,
        position.heading,
    ]
    .map(|value| reported(value).map_or_else(String::new, |value| value.to_string()))
}

fn reported(value: Option<f64>) -> Option<f64> {
    value.filter(|value| *value != 0.0 && !value.is_nan())
}

/// Ties the session fields together, so that none can be changed alone.
fn seal(context: &Context, flags: Flags) -> u32 {
    let build = context.build;
    let state = match context.seal_start {
        (sealed, state) if sealed == flags => state,
        _ => seal_start(
            build,
            &context.device.profile().timezone,
            flags,
            context.seed,
        ),
    };

    let mut seal = Mix {
        table: &build.mix_table,
        state,
    };
    write!(seal, "{}{}", context.server_ms(), context.kind()).expect("hashing text");
    seal.state
}

/// The part of the seal that stays the same until the page raises a flag.
pub fn seal_start(build: &Build, timezone: &str, flags: Flags, seed: u32) -> u32 {
    let mut seal = Mix {
        table: &build.mix_table,
        state: 0,
    };
    let Flags {
        detections,
        tampering,
    } = flags;
    write!(seal, "{seed}{tampering}{detections}{timezone}{seed}").expect("hashing text");
    seal.state
}
