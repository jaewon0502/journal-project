//! What the editor types: an article number, a date and a law name.

use std::fmt;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

/// `제7조` or `제7조의2`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArticleNumber {
    main: u16,
    branch: Option<u16>,
}

impl ArticleNumber {
    /// The form the service takes: `7` or `7의2`.
    pub(crate) fn key(self) -> String {
        self.branch.map_or(self.main.to_string(), |branch| format!("{}의{branch}", self.main))
    }
}

impl fmt::Display for ArticleNumber {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "제{}조", self.main)?;
        self.branch.map_or(Ok(()), |branch| write!(f, "의{branch}"))
    }
}

impl FromStr for ArticleNumber {
    type Err = ();

    /// Reads `7`, `7조`, `제7조`, `7의2` and `제7조의2`, and nothing below an article.
    fn from_str(typed: &str) -> Result<Self, ()> {
        let compact: String = typed.chars().filter(|c| !c.is_whitespace()).collect();
        let rest = compact.strip_prefix('제').unwrap_or(&compact);
        let (main, rest) = number(rest)?;
        let rest = rest.strip_prefix('조').unwrap_or(rest);
        let branch = match rest.strip_prefix('의') {
            Some(rest) => {
                let (branch, rest) = number(rest)?;
                rest.is_empty().then_some(Some(branch)).ok_or(())?
            }
            None => rest.is_empty().then_some(None).ok_or(())?,
        };
        Ok(Self { main, branch })
    }
}

/// A positive number at the start of `text`, and what follows it.
fn number(text: &str) -> Result<(u16, &str), ()> {
    let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    let value = text[..end].parse().map_err(|_| ())?;
    if value == 0 { Err(()) } else { Ok((value, &text[end..])) }
}

/// A calendar day, kept as `YYYYMMDD` so that dates compare in order.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date(String);

impl Date {
    /// Today in Korea, where the laws take effect, whatever zone the computer is in.
    pub fn today() -> Self {
        let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |passed| passed.as_secs());
        Self::from_days((seconds + 9 * 60 * 60) / (24 * 60 * 60))
    }

    fn from_days(mut days: u64) -> Self {
        let mut year = 1970;
        while days >= 365 + u64::from(leap(year)) {
            days -= 365 + u64::from(leap(year));
            year += 1;
        }
        let mut month = 1;
        while days >= u64::from(month_days(year, month)) {
            days -= u64::from(month_days(year, month));
            month += 1;
        }
        Self(format!("{year:04}{month:02}{:02}", days + 1))
    }

    /// The form the service takes: `YYYYMMDD`.
    pub(crate) fn key(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}-{}-{}", &self.0[..4], &self.0[4..6], &self.0[6..])
    }
}

impl FromStr for Date {
    type Err = ();

    /// Reads `2005-01-01` and `20050101`, and only days that exist.
    fn from_str(typed: &str) -> Result<Self, ()> {
        let bytes = typed.as_bytes();
        let dashed = bytes.len() == 10 && bytes[4] == b'-' && bytes[7] == b'-';
        let digits = if dashed { typed.replace('-', "") } else { typed.to_owned() };
        if digits.len() != 8 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(());
        }
        let part = |from: usize, to: usize| digits[from..to].parse::<u32>().map_err(|_| ());
        let (year, month, day) = (part(0, 4)?, part(4, 6)?, part(6, 8)?);
        if !(1..=12).contains(&month) || !(1..=month_days(year, month)).contains(&day) {
            return Err(());
        }
        Ok(Self(digits))
    }
}

fn leap(year: u32) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

fn month_days(year: u32, month: u32) -> u32 {
    match month {
        2 => 28 + u32::from(leap(year)),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Whether two law names are the same. Editors drop the spaces, and type any of several middle dots.
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    let plain = |name: &str| -> String {
        name.chars()
            .filter(|c| !c.is_whitespace() && !"「」".contains(*c))
            .map(|c| if "·・‧∙•".contains(c) { 'ㆍ' } else { c })
            .collect()
    };
    plain(a) == plain(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn article_numbers() {
        for (typed, shown, key) in [
            ("7", "제7조", "7"),
            ("7조", "제7조", "7"),
            ("제7조", "제7조", "7"),
            ("7의2", "제7조의2", "7의2"),
            ("제 7조의 2", "제7조의2", "7의2"),
            ("제1118조", "제1118조", "1118"),
        ] {
            let article: ArticleNumber = typed.parse().unwrap();
            assert_eq!((article.to_string(), article.key()), (shown.to_owned(), key.to_owned()));
        }
        for typed in
            ["", "0", "제조", "7의", "7의0", "제7조제2항", "7-2", "7.2", "일곱", "99999", "제7조의2의3"]
        {
            assert!(typed.parse::<ArticleNumber>().is_err(), "{typed}");
        }
    }

    #[test]
    fn dates() {
        for typed in ["2005-01-01", "20050101"] {
            let date: Date = typed.parse().unwrap();
            assert_eq!((date.to_string().as_str(), date.key()), ("2005-01-01", "20050101"));
        }
        assert!("2024-02-29".parse::<Date>().is_ok());
        for typed in
            ["2023-02-29", "2005-13-01", "2005-00-10", "2005-1-1", "200501", "2005/01/01", "이천오년"]
        {
            assert!(typed.parse::<Date>().is_err(), "{typed}");
        }
        assert_eq!(Date::from_days(0).to_string(), "1970-01-01");
        assert_eq!(Date::from_days(11_016).to_string(), "2000-02-29");
        assert_eq!(Date::from_days(20_819).to_string(), "2027-01-01");
    }

    #[test]
    fn law_names() {
        assert!(same_name("국경일에관한법률", "국경일에 관한 법률"));
        assert!(same_name(
            "「남녀고용평등과 일·가정 양립 지원에 관한 법률」",
            "남녀고용평등과 일ㆍ가정 양립 지원에 관한 법률"
        ));
        assert!(!same_name("민법", "난민법"));
    }
}
