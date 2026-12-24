//! The time of a decision. The caller reads the clock.

use journal_source::re;
use std::fmt;

/// Milliseconds since 1970 in UTC, as `Date.now()` returns them. Prints like `toISOString()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Timestamp(pub i64);

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        const DAY: i64 = 86_400_000;
        let (year, month, day) = date(self.0.div_euclid(DAY));
        let time = self.0.rem_euclid(DAY);
        match year {
            0..=9999 => write!(f, "{year:04}")?,
            _ => write!(f, "{year:+07}")?,
        }
        let (hour, minute) = (time / 3_600_000, time / 60_000 % 60);
        write!(f, "-{month:02}-{day:02}T{hour:02}:{minute:02}:{:02}.{:03}Z", time / 1000 % 60, time % 1000)
    }
}

/// The Gregorian date of a day counted from 1970-01-01.
fn date(days: i64) -> (i64, i64, i64) {
    // Years start in March here, so a leap day is the last day of its year.
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

/// Whether `Date.parse` reads the text as an ISO 8601 date or time.
///
/// Browsers also guess at other spellings. Receipts never use them.
pub fn is_iso_date(text: &str) -> bool {
    // A `Date` ends in the year 275760.
    let in_range = text
        .get(..7)
        .and_then(|year| year.parse().ok())
        .is_none_or(|year| (-271_821..=275_760).contains(&year));
    in_range && re!(
        r"^(?:\d{4}|\+\d{6}|-(?!000000)\d{6})(?:-(?:0[1-9]|1[0-2])(?:-(?:0[1-9]|[12]\d|3[01]))?)?(?:T(?:(?:[01]\d|2[0-3]):[0-5]\d(?::[0-5]\d(?:\.\d+)?)?|24:00(?::00(?:\.0+)?)?)(?:Z|[+-](?:[01]\d|2[0-3]):[0-5]\d)?)?$"
    )
    .test(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_like_to_iso_string() {
        for (time, text) in [
            (0, "1970-01-01T00:00:00.000Z"),
            (-1, "1969-12-31T23:59:59.999Z"),
            (951_782_400_000, "2000-02-29T00:00:00.000Z"),
            (4_107_542_399_999, "2100-02-28T23:59:59.999Z"),
            (1_795_675_166_007, "2026-11-26T06:39:26.007Z"),
            (253_402_300_800_000, "+010000-01-01T00:00:00.000Z"),
            (-62_198_755_200_000, "-000001-01-01T00:00:00.000Z"),
        ] {
            assert_eq!(Timestamp(time).to_string(), text);
            assert!(is_iso_date(text), "{text}");
        }
    }

    #[test]
    fn other_texts_are_not_dates() {
        for text in [
            "",
            "어제",
            "2026-13-01",
            "2026-01-32",
            "2026-1-2",
            "2026-01-02T25:00Z",
            "-000000-01-01",
            "+999999-01-01",
        ] {
            assert!(!is_iso_date(text), "{text}");
        }
    }
}
