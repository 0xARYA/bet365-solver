//! Fields `q` and `r`: one bit for each thing the script holds against the visitor.

use super::description::reported_scripts;
use crate::page_state::PageState;
use crate::profile::Profile;
use builds::{Build, Script};

/// The time zone of a server, or of a browser that hides its own.
const HIDDEN_TIMEZONE: u32 = 1 << 12;
const BETTING_TOOL: u32 = 1 << 29;

/// Raised in `q`.
const NO_POINTER: u32 = 1 << 23;

/// Raised in `q` together with their counterparts in `r`.
const MOSCOW_TIMEZONE: u32 = 1 << 5;
const NAMED_BETTING_TOOL: u32 = 1 << 13;

/// Visitors from here may have any time zone.
const EXEMPT_COUNTRY: &str = "48";

const TOOL_SCRIPTS: &[&str] = &["prompt.js", "jquery", "arbmate"];
/// A browser extension, by its id.
const NAMED_TOOL_SCRIPTS: &[&str] = &["fjkmabmdepjfammlpliljpnbhleegehm"];
const TOOL_REFERRERS: &[&str] = &["oddsrabbit"];
const NAMED_TOOL_REFERRERS: &[&str] = &["betburger", "zoot"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flags {
    /// Field `q`.
    pub detections: u32,
    /// Field `r`.
    pub tampering: u32,
}

impl Flags {
    pub fn new(build: &Build, profile: &Profile, page: &PageState) -> Self {
        let mut flags = Self {
            detections: profile.detection_flags,
            tampering: profile.tamper_flags,
        };
        flags.raise(page.detection_flags, page.tamper_flags);
        if build.script == Script::Sportsbook && profile.no_pointer {
            flags.raise(NO_POINTER, 0);
        }
        flags.check_timezone(profile, page);
        flags.check_tools(page);

        // The casino's script has one field for both.
        if build.script == Script::Casino {
            flags.detections |= flags.tampering;
            flags.tampering = 0;
        }
        flags
    }

    fn raise(&mut self, detections: u32, tampering: u32) {
        self.detections |= detections;
        self.tampering |= tampering;
    }

    fn check_timezone(&mut self, profile: &Profile, page: &PageState) {
        let country = page
            .user
            .as_ref()
            .and_then(|user| user.country_id.as_deref());

        let may_hide = page.is_exempt || profile.is_app() || country == Some(EXEMPT_COUNTRY);

        match profile.timezone.as_str() {
            "UTC" | "Etc/Unknown" if !may_hide => self.raise(0, HIDDEN_TIMEZONE),
            "Europe/Moscow" => self.raise(MOSCOW_TIMEZONE, HIDDEN_TIMEZONE),
            _ => {}
        }
    }

    fn check_tools(&mut self, page: &PageState) {
        for script in reported_scripts(page) {
            self.check_tool(script, TOOL_SCRIPTS, NAMED_TOOL_SCRIPTS);
        }
        self.check_tool(&page.referrer, TOOL_REFERRERS, NAMED_TOOL_REFERRERS);
    }

    fn check_tool(&mut self, address: &str, tools: &[&str], named_tools: &[&str]) {
        let mentions = |names: &[&str]| names.iter().any(|name| address.contains(name));

        if mentions(tools) {
            self.raise(0, BETTING_TOOL);
        }
        if mentions(named_tools) {
            self.raise(NAMED_BETTING_TOOL, BETTING_TOOL);
        }
    }
}
