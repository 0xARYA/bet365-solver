/// A request about to be sent.
#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    pub(crate) url: &'a str,
    pub(crate) body: Option<&'a str>,
    pub(crate) sent_ms: Option<u64>,
}

impl<'a> Request<'a> {
    /// `url` may be absolute, or relative to the page.
    pub fn new(url: &'a str) -> Self {
        Self {
            url,
            body: None,
            sent_ms: None,
        }
    }

    /// The body, exactly as it will be sent.
    pub fn body(mut self, body: &'a str) -> Self {
        self.body = Some(body);
        self
    }

    /// Fixes the send time, in milliseconds since the epoch. Defaults to now.
    pub fn sent_at(mut self, sent_ms: u64) -> Self {
        self.sent_ms = Some(sent_ms);
        self
    }
}

impl<'a> From<&'a str> for Request<'a> {
    fn from(url: &'a str) -> Self {
        Self::new(url)
    }
}
