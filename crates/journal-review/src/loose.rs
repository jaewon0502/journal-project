//! Reading JSON that a person may have edited: forms, work files and receipts.

use journal_source::js::trim;
use journal_source::re;
use serde::de::{Deserialize, DeserializeOwned, Deserializer};
use serde_json::Value;

/// A field whose presence and type are not known in advance.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Field<T> {
    #[default]
    Absent,
    Null,
    /// A value of another type.
    Malformed(Value),
    Given(T),
}

impl<T> Field<T> {
    pub fn get(&self) -> Option<&T> {
        match self {
            Self::Given(value) => Some(value),
            _ => None,
        }
    }
    /// `value == null`.
    pub fn is_nullish(&self) -> bool {
        matches!(self, Self::Absent | Self::Null)
    }
    /// `key in object`.
    pub fn is_present(&self) -> bool {
        !matches!(self, Self::Absent)
    }
    pub fn is_malformed(&self) -> bool {
        matches!(self, Self::Malformed(_))
    }
}

impl Field<String> {
    /// The text, empty when there is none.
    pub fn text(&self) -> &str {
        self.get().map_or("", String::as_str)
    }
    /// `Boolean(value)`.
    pub fn is_truthy(&self) -> bool {
        match self {
            Self::Malformed(value) => is_truthy(value),
            field => !field.text().is_empty(),
        }
    }
}

impl<T> From<Option<T>> for Field<T> {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Absent, Self::Given)
    }
}

impl<'de, T: DeserializeOwned> Deserialize<'de> for Field<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        if value.is_null() {
            return Ok(Self::Null);
        }
        Ok(match T::deserialize(&value) {
            Ok(given) => Self::Given(given),
            Err(_) => Self::Malformed(value),
        })
    }
}

/// The fields of an object. Anything else reads like an object without fields.
pub fn read<T: DeserializeOwned + Default>(value: &Value) -> T {
    if value.is_object() { T::deserialize(value).unwrap_or_default() } else { T::default() }
}

/// `Boolean(value)`.
pub fn is_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `Number(text)`.
pub fn number(text: &str) -> f64 {
    let text = trim(text);
    let radix = match text.get(..2) {
        Some("0x" | "0X") => 16,
        Some("0o" | "0O") => 8,
        Some("0b" | "0B") => 2,
        _ if text.is_empty() => return 0.0,
        // Rust also reads `inf` and `nan`.
        _ if !re!(r"^[+-]?(?:Infinity|[\d.][\d.eE+-]*)$").test(text) => return f64::NAN,
        _ => return text.parse().unwrap_or(f64::NAN),
    };
    let digits = Some(&text[2..]).filter(|digits| !digits.starts_with('+'));
    digits.and_then(|digits| u32::from_str_radix(digits, radix).ok()).map_or(f64::NAN, f64::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[derive(Default, serde::Deserialize)]
    #[serde(default)]
    struct Form {
        reason: Field<String>,
        ids: Field<Vec<String>>,
    }

    #[test]
    fn keeps_the_difference_between_absent_null_and_another_type() {
        let form: Form = read(&json!({"reason": null, "ids": ["a", 1]}));
        assert_eq!((form.reason, form.ids), (Field::Null, Field::Malformed(json!(["a", 1]))));
        let form: Form = read(&json!({"ids": ["a"]}));
        assert_eq!((form.reason, form.ids.get().unwrap().len()), (Field::Absent, 1));
        let form: Form = read(&json!(["이유"]));
        assert!(!form.reason.is_present());
    }

    #[test]
    fn a_zero_is_malformed_and_falsy() {
        for (reason, truthy) in
            [(json!(0), false), (json!(false), false), (json!([]), true), (json!("이유"), true)]
        {
            let form: Form = read(&json!({ "reason": reason }));
            assert_eq!(form.reason.is_truthy(), truthy, "{:?}", form.reason);
        }
    }

    #[test]
    fn numbers_are_read_like_javascript() {
        for (text, expected) in [
            ("  ", 0.0),
            (" 2 ", 2.0),
            ("0x1", 1.0),
            ("0B10", 2.0),
            ("1.", 1.0),
            ("-.5e1", -5.0),
            ("+Infinity", f64::INFINITY),
        ] {
            assert_eq!(number(text), expected, "{text}");
        }
        for text in ["0x", "0x+1", "0b3", "na", "inf", "nan", "infinity", "1_0", "１", "."] {
            assert!(number(text).is_nan(), "{text}");
        }
    }
}
