//! Notes on the figures of a sentence that the cited excerpts do not show.
//!
//! The notes are advice beside a row. They change no verdict and are never stored.
//! The check itself is not written yet: every answer is empty.

use serde::Serialize;

/// Why a figure has a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// No excerpt has the value.
    Missing,
    /// The value stands there with another unit, such as % for %p.
    Unit,
    /// A page, table or article number differs from the labels in the excerpts.
    Label,
    /// The value stands only beside another item or year.
    OtherItem,
    /// The sentence names a year and no excerpt does.
    NoYear,
}

/// A figure that the excerpts do not hold.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Unsupported {
    /// UTF-16 offsets into the sentence.
    pub start: usize,
    pub end: usize,
    /// The words between the offsets.
    pub text: String,
    pub reason: Reason,
}

/// A figure that follows from the excerpts in one step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Calculated {
    /// UTF-16 offsets into the sentence.
    pub start: usize,
    pub end: usize,
    /// The words between the offsets.
    pub text: String,
    /// The calculation for the editor: `52억 원 - 47억 원 = 5억 원`.
    pub how: String,
}

/// The figures of a sentence that need a note, in their order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct NumberCheck {
    pub unsupported: Vec<Unsupported>,
    pub calculated: Vec<Calculated>,
}

/// Compare the figures of a sentence with all excerpts together. Speech sources and content
/// sources need a call each: a transcript holds every figure that the speaker said.
pub fn unsupported_numbers(_sentence: &str, _excerpts: &[String]) -> NumberCheck {
    NumberCheck::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_note_has_the_names_of_the_page() {
        let reasons = [Reason::Missing, Reason::Unit, Reason::Label, Reason::OtherItem, Reason::NoYear];
        assert_eq!(json!(reasons), json!(["missing", "unit", "label", "other-item", "no-year"]));
        let note = Unsupported { start: 5, end: 8, text: "50명".into(), reason: Reason::Missing };
        assert_eq!(json!(note), json!({"start": 5, "end": 8, "text": "50명", "reason": "missing"}));
    }
}
