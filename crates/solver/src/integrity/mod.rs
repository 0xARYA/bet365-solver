//! The value of the `X-Net-Sync-Term` header, which bet365 checks on signed requests.
//!
//! It is a list of length-prefixed fields describing the page and device, encrypted with
//! AES-128-CTR. The key is fixed in the script and the counter travels in the clear.

mod cipher;
mod context;
mod description;
mod fingerprint;
mod flags;
mod hashes;
mod payload;
mod push;
mod record;

use base64::{Engine, engine::general_purpose::STANDARD};

pub use context::Context;
pub use fingerprint::encode as fingerprint;
pub use flags::Flags;
pub use payload::seal_start;
pub use push::is_push;

/// Lowercased as HTTP/2 sends it.
pub const NAME: &str = "x-net-sync-term";

/// Enough for most tokens; longer ones grow the buffer.
const TYPICAL_LENGTH: usize = 2048;

/// The header value. `filler` goes between prefix and counter.
pub fn token(context: &Context, filler: &[u8]) -> String {
    let counter = cipher::initial_counter(context.sent_ms, context.seed);

    let mut token = Vec::with_capacity(TYPICAL_LENGTH);
    token.extend_from_slice(&context.prefix());
    token.extend_from_slice(filler);
    token.extend_from_slice(&counter);

    let payload_start = token.len();
    payload::write(&mut token, context);
    cipher::apply(&context.build.key, &counter, &mut token[payload_start..]);
    STANDARD.encode(&token)
}
