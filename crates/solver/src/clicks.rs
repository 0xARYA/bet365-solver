use std::collections::HashMap;

use builds::Script;

/// Clicks on one element before the script asks whether they all hit the same spot.
const CLICKS_ALLOWED: u32 = 3;

/// Where the elements of a page were clicked.
#[derive(Debug, Clone, Default)]
pub struct Clicks(HashMap<String, Element>);

#[derive(Debug, Clone)]
struct Element {
    spot: (f64, f64),
    has_moved: bool,
    clicks: u32,
}

impl Clicks {
    pub fn add(&mut self, element: &str, spot: (f64, f64)) {
        let element = self.0.entry(element.to_owned()).or_insert(Element {
            spot,
            has_moved: false,
            clicks: 0,
        });
        element.clicks += 1;
        element.has_moved |= element.spot != spot;
    }

    /// Whether so many elements were clicked on one spot only that the script takes the clicks
    /// for a program's.
    pub fn look_automated(&self, script: Script) -> bool {
        // The members script also counts its own list of click times as an element.
        let allowed = match script {
            Script::Members => 2,
            Script::Sportsbook | Script::Casino => 3,
        };
        let elements = self.0.values();
        let repeated =
            elements.filter(|element| element.clicks > CLICKS_ALLOWED && !element.has_moved);
        repeated.count() > allowed
    }
}
