//! Live-data push topics, which the sportsbook reports only on requests to `/zap/`.

use super::Context;
use super::record::Record;

/// The subscribed-topic count and the connection it belongs to.
pub fn write_subscription(record: &mut Record, context: &Context) {
    let page = context.page;
    let connection = page.connection_id.as_deref().filter(|id| !id.is_empty());
    let sportsbook = page.sportsbook.as_ref();
    let topics = sportsbook.and_then(|sportsbook| sportsbook.subscribed_topics);

    if is_push_request(context)
        && let (Some(topics), Some(connection)) = (topics, connection)
    {
        record.integer("i_pc", topics.into());
        record.text("pc", connection);
    }
}

/// The topics this request subscribes to and unsubscribes from.
///
/// The script also cuts long lists at 1023 characters, but its interpreter then restores the
/// uncut ones, so they are sent whole.
pub fn write_batch(record: &mut Record, context: &Context) {
    let Some(sportsbook) = context.page.sportsbook.as_ref() else {
        return;
    };
    if !is_push_request(context) {
        return;
    }

    let subscribe = sportsbook.subscribe.as_deref();
    let subscribe = subscribe.filter(|list| !list.is_empty());
    let unsubscribe = sportsbook.unsubscribe.as_deref();
    let unsubscribe = unsubscribe.filter(|list| !list.is_empty());

    match (subscribe, unsubscribe) {
        (Some(subscribe), Some(unsubscribe)) => {
            record.display("pub", format_args!("s{subscribe}|u{unsubscribe}"));
        }
        (Some(subscribe), None) => record.display("pub", format_args!("s{subscribe}")),
        (None, Some(unsubscribe)) => record.display("pub", format_args!("u{unsubscribe}")),
        (None, None) => {}
    }
}

fn is_push_request(context: &Context) -> bool {
    is_push(context.raw_url)
}

/// Whether the address, as the page writes it, is that of live data.
pub fn is_push(url: &str) -> bool {
    url.starts_with("/zap/")
}
