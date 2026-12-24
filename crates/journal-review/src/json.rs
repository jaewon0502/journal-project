//! `JSON.stringify` and the checksums made from it.

use journal_source::digest::sha256_text;
use serde::Serialize;
use serde_json::Value;
use std::cell::RefCell;
use std::cmp::Ordering;
use url::{ParseError, Url};

thread_local! {
    static HALVES: RefCell<Vec<(char, u16)>> = const { RefCell::new(Vec::new()) };
}

/// Run `work` on text in which each `char` stands in for half of a surrogate pair,
/// which a Rust string cannot hold. Checksums still cover the original text.
pub fn with_halves<T>(halves: &[(char, u16)], work: impl FnOnce() -> T) -> T {
    HALVES.set(halves.to_vec());
    let result = work();
    HALVES.set(vec![]);
    result
}

/// `JSON.stringify(value)` for a value without fractions. Fields keep their order.
pub(crate) fn stringify(value: &impl Serialize) -> String {
    let text =
        serde_json::to_string(value).expect("the value has only text, booleans, small integers and lists");
    HALVES.with_borrow(|halves| {
        // JSON.stringify escapes half of a pair.
        halves.iter().fold(text, |text, (stand_in, half)| text.replace(*stand_in, &format!("\\u{half:04x}")))
    })
}

/// `new URL(address)`, which writes U+FFFD in place of half of a surrogate pair.
pub(crate) fn parse_url(address: &str) -> Result<Url, ParseError> {
    HALVES.with_borrow(|halves| {
        let text =
            halves.iter().fold(address.to_owned(), |text, (stand_in, _)| text.replace(*stand_in, "\u{fffd}"));
        Url::parse(&text)
    })
}

/// The order of `<` and `sort()` for the original text, by UTF-16 code unit.
pub(crate) fn compare(a: &str, b: &str) -> Ordering {
    HALVES.with_borrow(|halves| {
        let original = |unit: u16| {
            let half = halves.iter().find(|(stand_in, _)| *stand_in as u32 == u32::from(unit));
            half.map_or(unit, |(_, half)| *half)
        };
        a.encode_utf16().map(original).cmp(b.encode_utf16().map(original))
    })
}

/// The SHA-256 of the JSON text. Saved receipts carry this checksum.
pub(crate) fn digest(value: &impl Serialize) -> String {
    sha256_text(&stringify(value))
}

/// The SHA-256 of `JSON.stringify(value)` for any parsed JSON.
pub fn digest_value(value: &Value) -> String {
    let mut text = String::new();
    write_value(value, &mut text);
    sha256_text(&text)
}

fn write_value(value: &Value, out: &mut String) {
    match value {
        Value::Number(number) => out.push_str(&number_text(number.as_f64().unwrap_or_default())),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(item, out);
            }
            out.push(']');
        }
        Value::Object(fields) => {
            // JavaScript lists array indexes first, in numeric order.
            let mut fields: Vec<_> =
                fields.iter().map(|(key, value)| (array_index(key), key, value)).collect();
            fields.sort_by_key(|(index, ..)| index.unwrap_or(u32::MAX));
            out.push('{');
            for (i, (_, key, value)) in fields.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&stringify(key));
                out.push(':');
                write_value(value, out);
            }
            out.push('}');
        }
        Value::Null | Value::Bool(_) | Value::String(_) => out.push_str(&stringify(value)),
    }
}

/// The key as an array index, below 2^32 - 1.
fn array_index(key: &str) -> Option<u32> {
    let index = key.parse::<u32>().ok().filter(|index| *index != u32::MAX)?;
    (index.to_string() == key).then_some(index)
}

/// `String(number)` for a finite number.
pub(crate) fn number_text(number: f64) -> String {
    if number == 0.0 {
        return "0".into();
    }
    // Rust prints the same shortest digits, in one fixed layout.
    let scientific = format!("{:e}", number.abs());
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let digits = mantissa.replace('.', "");
    let point = exponent.parse::<i32>().unwrap_or_default() + 1;
    let count = digits.len() as i32;
    let text = if count <= point && point <= 21 {
        digits + &"0".repeat((point - count) as usize)
    } else if 0 < point && point <= 21 {
        format!("{}.{}", &digits[..point as usize], &digits[point as usize..])
    } else if -6 < point && point <= 0 {
        format!("0.{}{digits}", "0".repeat(-point as usize))
    } else {
        let fraction = if count > 1 { format!(".{}", &digits[1..]) } else { String::new() };
        format!("{}{fraction}e{:+}", &digits[..1], point - 1)
    };
    if number < 0.0 { format!("-{text}") } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_print_like_javascript() {
        for (number, text) in [
            (0.0, "0"),
            (-0.0, "0"),
            (1.0, "1"),
            (-1.5, "-1.5"),
            (66.66666666666667, "66.66666666666667"),
            (0.000001, "0.000001"),
            (0.0000001, "1e-7"),
            (1.25e-7, "1.25e-7"),
            (1e20, "100000000000000000000"),
            (1e21, "1e+21"),
            (1.5e300, "1.5e+300"),
            (12345678901234567890.0, "12345678901234567000"),
            (5e-324, "5e-324"),
        ] {
            assert_eq!(number_text(number), text);
        }
    }

    #[test]
    fn half_a_surrogate_pair_is_escaped() {
        let halves = [('\u{e000}', 0xd83d), ('\u{e001}', 0xde00)];
        let text = with_halves(&halves, || stringify(&("가\u{e000}", "\u{e001}\u{e002}")));
        assert_eq!(text, "[\"가\\ud83d\",\"\\ude00\u{e002}\"]");
        assert_eq!(stringify(&"\u{e000}"), "\"\u{e000}\"");
    }

    #[test]
    fn addresses_and_order_follow_the_original_halves() {
        let halves = [('\u{e000}', 0xde00), ('\u{e001}', 0xd83d)];
        with_halves(&halves, || {
            let address = parse_url("https://a.example/\u{e000}.pdf").map(String::from);
            assert_eq!(address.as_deref(), Ok("https://a.example/%EF%BF%BD.pdf"));
            // The halves sort by their own numbers, and before every other private character.
            assert_eq!(compare("\u{e001}", "\u{e000}"), Ordering::Less);
            assert_eq!(compare("b\u{e001}", "b😀"), Ordering::Less);
            assert_eq!(compare("\u{e000}", "\u{e002}"), Ordering::Less);
        });
        assert_eq!(compare("\u{e001}", "\u{e000}"), Ordering::Greater);
    }

    #[test]
    fn values_print_like_javascript() {
        let value =
            serde_json::from_str(r#"{"b":1.0,"2":[],"a":"\u001f\u007f\u2028\"/","1":null,"01":true}"#);
        let mut text = String::new();
        write_value(&value.unwrap(), &mut text);
        assert_eq!(text, "{\"1\":null,\"2\":[],\"b\":1,\"a\":\"\\u001f\u{7f}\u{2028}\\\"/\",\"01\":true}");
    }
}
