use std::fmt;

/// Why no headers could be computed for a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeadersError {
    /// The page's host or the request's address is not valid.
    Url(url::ParseError),
    /// The script needs this value of the [`PageState`](crate::PageState), which is missing or
    /// malformed.
    PageValue(&'static str),
}

impl From<url::ParseError> for HeadersError {
    fn from(cause: url::ParseError) -> Self {
        Self::Url(cause)
    }
}

impl fmt::Display for HeadersError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Url(cause) => write!(formatter, "invalid address: {cause}"),
            Self::PageValue(name) => write!(formatter, "page value `{name}` is missing or invalid"),
        }
    }
}

impl std::error::Error for HeadersError {}

/// Why a downloaded page could not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageError {
    /// Not a page of the sportsbook, the members area or the casino. A block page reads as
    /// this too.
    NotSupported,
    /// The site no longer supplies this value where it used to, or it was not passed on whole.
    Missing(&'static str),
    /// The build was read from the script of another kind of page.
    WrongBuild,
}

impl fmt::Display for PageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSupported => write!(formatter, "not a page this solver knows"),
            Self::Missing(name) => write!(formatter, "the page has no usable `{name}`"),
            Self::WrongBuild => write!(formatter, "the build belongs to another kind of page"),
        }
    }
}

impl std::error::Error for PageError {}
