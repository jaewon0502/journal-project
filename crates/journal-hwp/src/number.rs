//! Automatic numbers: their shapes and the counters of numbered paragraphs.

use crate::Error;
use crate::bytes::MAX_UNPACKED;
use crate::model::{Caution, Cautions};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Digit,
    CircledDigit,
    Roman {
        capital: bool,
    },
    /// Consecutive characters from the first one, up to a count.
    Run(char, u32),
    /// The characters of a fixed list.
    List(&'static str),
    /// Korean or Chinese numerals up to 99, from the characters for one to ten.
    Counted(&'static str),
    /// A symbol that the writer chose, such as *, in place of the number.
    Symbol(char),
}

/// The number and the name of the shape whose symbol is stored beside it.
pub const SYMBOL_CODE: u32 = 0x81;
pub const SYMBOL_NAME: &str = "USER_CHAR";

const SYLLABLES: Shape = Shape::List("가나다라마바사아자차카타파하");
const JAMO: Shape = Shape::List("ㄱㄴㄷㄹㅁㅂㅅㅇㅈㅊㅋㅌㅍㅎ");

/// The shapes by their number in HWP and their name in HWPX.
const SHAPES: [(&str, Shape); 17] = [
    ("DIGIT", Shape::Digit),
    ("CIRCLED_DIGIT", Shape::CircledDigit),
    ("ROMAN_CAPITAL", Shape::Roman { capital: true }),
    ("ROMAN_SMALL", Shape::Roman { capital: false }),
    ("LATIN_CAPITAL", Shape::Run('A', 26)),
    ("LATIN_SMALL", Shape::Run('a', 26)),
    ("CIRCLED_LATIN_CAPITAL", Shape::Run('Ⓐ', 26)),
    ("CIRCLED_LATIN_SMALL", Shape::Run('ⓐ', 26)),
    ("HANGUL_SYLLABLE", SYLLABLES),
    ("CIRCLED_HANGUL_SYLLABLE", Shape::Run('㉮', 14)),
    ("HANGUL_JAMO", JAMO),
    ("CIRCLED_HANGUL_JAMO", Shape::Run('㉠', 14)),
    ("HANGUL_PHONETIC", Shape::Counted("일이삼사오육칠팔구십")),
    ("IDEOGRAPH", Shape::Counted("一二三四五六七八九十")),
    ("CIRCLED_IDEOGRAPH", Shape::Run('㊀', 10)),
    ("DECAGON_CIRCLE", Shape::List("갑을병정무기경신임계")),
    ("DECAGON_CIRCLE_HANJA", Shape::List("甲乙丙丁戊己庚辛壬癸")),
];

impl Shape {
    pub fn from_code(code: u32) -> Option<Self> {
        SHAPES.get(code as usize).map(|(_, shape)| *shape)
    }

    pub fn from_name(name: &str) -> Option<Self> {
        SHAPES.iter().find(|(known, _)| *known == name).map(|(_, shape)| *shape)
    }

    /// `None` past the end of a sequence, where Hangul's own continuation is not documented.
    pub fn write(self, n: u32) -> Option<String> {
        let nth = |list: &str| list.chars().nth(n.checked_sub(1)? as usize).map(String::from);
        let from = |first: char, n: u32| char::from_u32(first as u32 + n - 1).map(String::from);
        match self {
            Self::Digit => Some(n.to_string()),
            Self::CircledDigit => match n {
                1..=20 => from('①', n),
                21..=35 => from('㉑', n - 20),
                36..=50 => from('㊱', n - 35),
                _ => None,
            },
            Self::Roman { capital } => {
                let text = roman(n)?;
                Some(if capital { text } else { text.to_lowercase() })
            }
            Self::Run(first, count) => (1..=count).contains(&n).then(|| from(first, n))?,
            Self::List(list) => nth(list),
            Self::Symbol(symbol) => Some(symbol.into()),
            Self::Counted(numerals) => {
                let numeral = |n: u32| numerals.chars().nth(n as usize - 1);
                let (tens, ones) = (n / 10, n % 10);
                if !(1..100).contains(&n) {
                    return None;
                }
                let tens_digit = (tens > 1).then(|| numeral(tens)).flatten();
                let ten = (tens > 0).then(|| numeral(10)).flatten();
                let ones_digit = (ones > 0).then(|| numeral(ones)).flatten();
                Some([tens_digit, ten, ones_digit].into_iter().flatten().collect())
            }
        }
    }
}

fn roman(mut n: u32) -> Option<String> {
    const PARTS: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    if !(1..4000).contains(&n) {
        return None;
    }
    let mut text = String::new();
    for (value, letters) in PARTS {
        while n >= value {
            text += letters;
            n -= value;
        }
    }
    Some(text)
}

/// One level of a numbering definition, such as `^1.` or `(^5)`.
pub struct Level {
    pub format: String,
    pub shape: Option<Shape>,
    pub start: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum List {
    #[default]
    None,
    /// A numbered heading, whose definition the section names.
    Outline(usize),
    /// Definition and level, counted from 0.
    Number(u32, usize),
    Bullet(u32),
}

/// The numbers and bullets that Hangul puts in front of paragraphs.
#[derive(Default)]
pub struct Lists {
    numberings: HashMap<u32, Vec<Level>>,
    bullets: HashMap<u32, String>,
    /// The numbering of headings in the current section.
    pub outline: u32,
    counters: Counters,
    /// The bytes of all marks so far.
    written: usize,
}

impl Lists {
    pub fn new(numberings: HashMap<u32, Vec<Level>>, bullets: HashMap<u32, String>) -> Self {
        Self { numberings, bullets, ..Default::default() }
    }

    /// What is printed in front of the next paragraph of `list`.
    pub fn mark(&mut self, list: List, cautions: &mut Cautions) -> Result<Option<String>, Error> {
        let mark = self.next(list, cautions)?;
        // A long mark in front of every paragraph would fill the memory.
        self.written += mark.as_ref().map_or(0, String::len);
        if self.written > MAX_UNPACKED { Err(Error::TooLarge) } else { Ok(mark) }
    }

    fn next(&mut self, list: List, cautions: &mut Cautions) -> Result<Option<String>, Error> {
        const BROKEN: Error = Error::Damaged("문단 번호");
        let (id, level) = match list {
            List::None => return Ok(None),
            List::Bullet(id) => return self.bullets.get(&id).cloned().map(Some).ok_or(BROKEN),
            List::Outline(level) => (self.outline, level),
            List::Number(id, level) => (id, level),
        };
        // Headings without a numbering definition are printed without a number.
        if id == 0 {
            return Ok(None);
        }
        let levels = self.numberings.get(&id).ok_or(BROKEN)?;
        let mark = self.counters.next(id, levels, level);
        if mark.as_ref().is_some_and(String::is_empty) {
            return Ok(None);
        }
        cautions.add(if mark.is_some() { Caution::Numbering } else { Caution::UnknownNumber }, 1);
        Ok(Some(mark.unwrap_or_else(|| UNKNOWN_NUMBER.into())))
    }
}

/// Stands in the text for a number whose shape is not known.
const UNKNOWN_NUMBER: &str = "[번호]";

/// The number of a note, a table or a picture.
pub struct Number {
    /// `None` for a shape that this reader does not know.
    pub shape: Option<Shape>,
    pub value: u32,
    pub before: Option<char>,
    pub after: Option<char>,
}

impl Number {
    pub fn print(&self, cautions: &mut Cautions) -> String {
        let number = self.shape.and_then(|shape| shape.write(self.value)).unwrap_or_else(|| {
            cautions.add(Caution::UnknownNumber, 1);
            UNKNOWN_NUMBER.into()
        });
        self.before
            .into_iter()
            .map(String::from)
            .chain([number])
            .chain(self.after.map(String::from))
            .collect()
    }
}

/// The running numbers of every list in the document.
#[derive(Default)]
struct Counters(HashMap<u32, Vec<Option<u32>>>);

impl Counters {
    /// The next number of a list as printed, or `None` if it cannot be written.
    fn next(&mut self, id: u32, levels: &[Level], level: usize) -> Option<String> {
        let counts = self.0.entry(id).or_default();
        counts.resize(levels.len(), None);
        let own = levels.get(level)?;
        counts[level] = Some(match counts[level] {
            Some(last) => last.checked_add(1)?,
            None => own.start,
        });
        counts[level + 1..].fill(None);
        let written = |index: usize| {
            let level = levels.get(index)?;
            level.shape?.write(counts[index].unwrap_or(level.start))
        };
        let mut text = String::new();
        let mut format = own.format.chars().peekable();
        while let Some(c) = format.next() {
            match (c, format.peek()) {
                ('^', Some(digit)) if digit.is_ascii_digit() && *digit != '0' => {
                    text += &written(digit.to_digit(10)? as usize - 1)?;
                    format.next();
                }
                // The numbers of all levels down to this one.
                ('^', Some(path @ ('n' | 'N'))) => {
                    let numbers = (0..=level).map(written).collect::<Option<Vec<_>>>()?;
                    text += &numbers.join(".");
                    if *path == 'N' {
                        text.push('.');
                    }
                    format.next();
                }
                _ => text.push(c),
            }
        }
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_every_shape() {
        let write = |code, n| Shape::from_code(code).unwrap().write(n);
        let third: Vec<_> = (0..17).map(|code| write(code, 3).unwrap()).collect();
        assert_eq!(third.join(" "), "3 ③ III iii C c Ⓒ ⓒ 다 ㉰ ㄷ ㉢ 삼 三 ㊂ 병 丙");
        assert_eq!(write(1, 21).unwrap(), "㉑");
        assert_eq!(write(1, 36).unwrap(), "㊱");
        assert_eq!(write(12, 21).unwrap(), "이십일");
        assert_eq!(write(12, 10).unwrap(), "십");
        assert_eq!(write(2, 1994).unwrap(), "MCMXCIV");
        for (code, n) in [(1, 51), (4, 27), (8, 15), (12, 100), (8, 0), (0x81, 1)] {
            assert_eq!(Shape::from_code(code).and_then(|shape| shape.write(n)), None, "{code} {n}");
        }
    }

    #[test]
    fn counts_each_level_of_each_list() {
        let level =
            |format: &str, code, start| Level { format: format.into(), shape: Shape::from_code(code), start };
        let levels = [level("제^1장", 0, 1), level("^2.", 8, 1), level("^n)", 0, 3)];
        let mut counters = Counters::default();
        let mut next = |id, depth| counters.next(id, &levels, depth).unwrap();
        assert_eq!(next(1, 0), "제1장");
        assert_eq!(next(1, 1), "가.");
        assert_eq!(next(1, 1), "나.");
        assert_eq!(next(1, 2), "1.나.3)");
        assert_eq!(next(2, 0), "제1장", "another list has its own numbers");
        assert_eq!(next(1, 0), "제2장");
        assert_eq!(next(1, 1), "가.", "a deeper level starts again");
        let last = [level("^1.", 0, u32::MAX)];
        assert_eq!(counters.next(3, &last, 0).unwrap(), "4294967295.");
        assert_eq!(counters.next(3, &last, 0), None, "no number follows");
    }
}
