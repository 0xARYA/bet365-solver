use super::hashes::{Fnv1a, sha256_hex};
use super::record::Record;
use crate::profile::Profile;

const UNSUPPORTED_COLOR: &str = "rgba(0, 0, 0, 0)";

/// In the order the script reads them, which its digest depends on.
const COLOR_NAMES: [&str; 38] = [
    "ActiveBorder",
    "ActiveCaption",
    "ActiveText",
    "AppWorkspace",
    "Background",
    "ButtonBorder",
    "ButtonFace",
    "ButtonHighlight",
    "ButtonShadow",
    "ButtonText",
    "Canvas",
    "CanvasText",
    "CaptionText",
    "Field",
    "FieldText",
    "GrayText",
    "Highlight",
    "HighlightText",
    "InactiveBorder",
    "InactiveCaption",
    "InactiveCaptionText",
    "InfoBackground",
    "InfoText",
    "LinkText",
    "Mark",
    "MarkText",
    "Menu",
    "MenuText",
    "Scrollbar",
    "ThreeDDarkShadow",
    "ThreeDFace",
    "ThreeDHighlight",
    "ThreeDLightShadow",
    "ThreeDShadow",
    "VisitedText",
    "Window",
    "WindowFrame",
    "WindowText",
];

/// The fields that depend only on the device, encoded.
pub fn encode(profile: &Profile) -> Vec<u8> {
    let colors = color_digest(profile);
    let [first, second] = profile
        .canvas_images
        .each_ref()
        .map(|image| Fnv1a::of(image));
    let width = profile.screen_width;
    let height = profile.screen_height;
    let cores = profile.hardware_concurrency;
    let device = format!("{colors}{first}{second}{width}x{height}{cores}");

    let mut encoded = Vec::new();
    let mut record = Record(&mut encoded);
    record.text("cc", &colors);
    record.integer("i_ca", first.into());
    record.integer("i_cb", second.into());
    record.integer("i_cr", profile.canvas_unstable.into());
    record.integer("i_df", Fnv1a::of(&device).into());
    record.integer("i_sw", width.into());
    record.integer("i_sh", height.into());
    record.integer("i_hc", cores.into());
    encoded
}

fn color_digest(profile: &Profile) -> String {
    let entries = COLOR_NAMES.map(|name| {
        let value = profile.system_colors.get(name);
        let value = value.map_or(UNSUPPORTED_COLOR, String::as_str);
        format!("\"{name}\":\"{value}\"")
    });
    sha256_hex(&format!("{{{}}}", entries.join(",")))
}
