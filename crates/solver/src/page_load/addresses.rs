//! Puts together the addresses of a page's scripts and servers as the page itself does.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Map, Value};
use url::Url;

use super::settings::{Settings, required, text};
use crate::error::PageError;

const STUN_PORT: u16 = 3478;

/// The modules a members page is made of.
#[derive(Deserialize)]
pub struct Manifest {
    #[serde(rename = "v")]
    pub version: String,
    #[serde(rename = "m")]
    modules: Map<String, Value>,
    #[serde(rename = "sp")]
    preloaded: Vec<Preloaded>,
}

#[derive(Deserialize)]
pub struct Preloaded {
    #[serde(rename = "m")]
    module: String,
    #[serde(rename = "c")]
    condition: String,
}

pub fn sportsbook_script(settings: &Settings) -> Result<String, PageError> {
    let modules = settings.get("CW").and_then(Value::as_array);
    let module = modules
        .and_then(|modules| modules.first()?.as_object())
        .ok_or(PageError::Missing("CW"))?;
    let (name, version) = (required(module, "M")?, required(module, "V")?);
    let root = required(settings, "BLOB_PATH")?;
    let site = required(settings, "SITE_NAME")?;
    Ok(format!("{root}js/{site}/{name}/{version}/{name}.js"))
}

/// The members area only serves its script together with the page's other modules, in the
/// order the page asks for them.
pub fn members_script(
    settings: &Settings,
    manifest: &Manifest,
    language: &str,
) -> Result<String, PageError> {
    let root = required(settings, "BLOB_LOCATION")?;
    let mut address = format!("{root}{language},userplatform,");

    let preloaded = manifest.preloaded.iter();
    for entry in preloaded.filter(|entry| matches!(entry.condition.as_str(), "y" | "c")) {
        let module = manifest.modules.get(&entry.module);
        let module = module
            .and_then(Value::as_object)
            .ok_or(PageError::Missing("module version"))?;
        let version = required(module, "v")?;
        let files = module.get("f").and_then(Value::as_u64).unwrap_or(0);
        let styles = if files & 2 != 0 { "S" } else { "" };
        let texts = if files & 1 != 0 { "L" } else { "" };
        address += &format!("{}/{version}/{styles}{texts}%7C", entry.module);
    }

    let (name, version) = (required(settings, "CWCM")?, required(settings, "CWCV")?);
    Ok(address + &format!("{name}/{version}/"))
}

pub fn stun_server(settings: &Settings) -> Option<String> {
    let host = STANDARD.decode(text(settings, "SSI")?).ok()?;
    let host = String::from_utf8(host).ok()?;
    Some(format!("{host}:{STUN_PORT}"))
}

/// The `src` of each script element in the page, as the browser resolves it.
pub fn script_addresses(url: &Url, html: &str) -> Vec<String> {
    html.split("<script")
        .skip(1)
        .filter_map(|rest| {
            let (tag, _) = rest.split_once('>')?;
            let (_, source) = tag.split_once("src=\"")?;
            let (source, _) = source.split_once('"')?;
            url.join(source).ok().map(String::from)
        })
        .collect()
}

pub fn join(url: &Url, address: &str) -> Result<Url, PageError> {
    url.join(address)
        .map_err(|_| PageError::Missing("valid address"))
}
