//! Why a call was refused.

use std::borrow::Cow;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The text is not an absolute web address. Callers replace this with a
    /// message about the field that holds the address.
    InvalidUrl,
    /// The two citations of a comparison may cover the same passage. Earlier
    /// versions accepted them, so the editor chooses again and keeps the text.
    ComparisonNeedsReview(String),
    /// A message for the editor.
    Refused(Cow<'static, str>),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::InvalidUrl => f.write_str("Invalid URL"),
            Self::ComparisonNeedsReview(message) => f.write_str(message),
            Self::Refused(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {}

impl From<url::ParseError> for Error {
    fn from(_: url::ParseError) -> Self {
        Self::InvalidUrl
    }
}

pub(crate) fn refuse<T>(message: impl Into<Cow<'static, str>>) -> Result<T> {
    Err(Error::Refused(message.into()))
}
