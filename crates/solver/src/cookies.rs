//! Reads the `Cookie` header the way the site's scripts read `document.cookie`.

use crate::page_state::Cookies;

impl Cookies {
    /// The values the scripts report, out of everything the browser would send.
    pub fn from_header(header: &str) -> Self {
        let session_id = cookie(header, "pstk", None).filter(|id| is_session_id(id));
        let user_id = cookie(header, "usdi", Some("uqid"));
        Self {
            // The script turns a missing one into text.
            session_id: session_id.unwrap_or("null").to_owned(),
            user_id: user_id.unwrap_or_default().to_owned(),
        }
    }
}

/// A cookie, or one `name=value` pair of a cookie that holds several.
pub fn cookie<'h>(header: &'h str, name: &str, attribute: Option<&str>) -> Option<&'h str> {
    let value = pair(header, ';', name)?;
    match attribute {
        Some(attribute) => pair(value, '&', attribute),
        None => Some(value),
    }
}

fn pair<'t>(text: &'t str, separator: char, name: &str) -> Option<&'t str> {
    let mut pairs = text
        .split(separator)
        .filter_map(|pair| pair.split_once('='));
    let (_, value) = pairs.find(|(key, _)| key.trim() == name)?;
    Some(value)
}

/// Holds 38 hexadecimal digits in a row, which is what the page looks for.
fn is_session_id(id: &str) -> bool {
    id.split(|character: char| !character.is_ascii_hexdigit())
        .any(|digits| digits.len() >= 38)
}
