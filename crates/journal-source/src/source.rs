//! Printed lines of a source document.

use crate::re;
use serde::{Deserialize, Serialize};

/// A printed line and its number among the lines that are not blank, from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row<'t> {
    pub paragraph: usize,
    pub text: &'t str,
}

/// The lines of a text, blank ones included.
pub(crate) fn lines(text: &str) -> Vec<&str> {
    re!(r"\r\n|[\r\n\u2028\u2029]").split(text)
}
