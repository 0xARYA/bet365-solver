//! Reads the values the site hands its own scripts as JSON.

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::error::PageError;

pub type Settings = Map<String, Value>;

#[derive(Deserialize)]
pub struct Config {
    #[serde(alias = "ns_weblib_util", alias = "ns_webconsolelib_util")]
    pub website: Website,
    #[serde(rename = "flashvars")]
    pub visitor: Settings,
}

#[derive(Deserialize)]
pub struct Website {
    #[serde(rename = "WebsiteConfig")]
    pub settings: Settings,
}

pub fn website_config(html: &str, assignment: &str) -> Option<Settings> {
    embedded::<Website>(html, assignment).map(|website| website.settings)
}

/// The JSON assigned to a variable in one of the page's inline scripts.
pub fn embedded<T: for<'de> Deserialize<'de>>(html: &str, assignment: &str) -> Option<T> {
    html.match_indices(assignment).find_map(|(at, _)| {
        let value = &html[at + assignment.len()..];
        T::deserialize(&mut serde_json::Deserializer::from_str(value)).ok()
    })
}

pub fn required(settings: &Settings, name: &'static str) -> Result<String, PageError> {
    text(settings, name).ok_or(PageError::Missing(name))
}

/// A value as the page's scripts would write it out.
pub fn text(settings: &Settings, name: &str) -> Option<String> {
    match settings.get(name)? {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => number.as_f64().map(|number| number.to_string()),
        _ => None,
    }
}
