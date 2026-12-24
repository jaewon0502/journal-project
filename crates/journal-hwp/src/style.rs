//! How characters look, as far as it decides whether and how to write them.

use crate::model::{Caution, Cautions};
use crate::number::List;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8);

impl Color {
    /// Hangul stores colors as 0x00BBGGRR, and a set top byte means no color.
    pub fn from_bgr(value: u32) -> Option<Self> {
        let [red, green, blue, unset] = value.to_le_bytes();
        (unset == 0).then_some(Self(red, green, blue))
    }

    fn is_close(self, other: Self) -> bool {
        let apart = |a: u8, b: u8| a.abs_diff(b) > 8;
        !(apart(self.0, other.0) || apart(self.1, other.1) || apart(self.2, other.2))
    }
}

/// What lies behind the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fill {
    /// Whatever is further behind shows through.
    #[default]
    None,
    Solid(Color),
    /// A picture, a pattern or a gradient.
    Other,
    /// Whatever the page shows behind a drawing that floats over it or stands in a group.
    Unknown,
}

impl Fill {
    pub const PAPER: Self = Self::Solid(Color(255, 255, 255));

    /// This fill, or the one behind it.
    pub fn over(self, behind: Self) -> Self {
        if self == Self::None { behind } else { self }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Script {
    #[default]
    Normal,
    Super,
    Sub,
}

#[derive(Clone, Copy, Debug)]
pub struct CharStyle {
    pub color: Color,
    pub fill: Fill,
    /// In hundredths of a point.
    pub size: i32,
    pub script: Script,
    pub struck: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ParaStyle {
    pub list: List,
    pub fill: Fill,
}

/// Writes characters as the reader of the printed page would see them.
#[derive(Default)]
pub struct Pen {
    pub cautions: Cautions,
}

impl Pen {
    pub fn write(&mut self, line: &mut String, text: &str, style: &CharStyle, behind: Fill) {
        let blank = text.trim().is_empty();
        let behind = style.fill.over(behind);
        let hidden = style.size <= 100 || matches!(behind, Fill::Solid(back) if back.is_close(style.color));
        if hidden && !blank {
            self.cautions.quote(Caution::Hidden, text);
            return;
        }
        if behind == Fill::Unknown && Color(255, 255, 255).is_close(style.color) && !blank {
            self.cautions.quote(Caution::Floating, text);
        }
        if style.struck && !blank {
            self.cautions.quote(Caution::Struck, text);
        }
        for c in text.chars() {
            match (c, style.script) {
                ('\n' | '\t', _) => line.push(c),
                (c, _) if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{a0}') => line.push(' '),
                // A flat 10³ would read as 103, and 5 with a note 2 as 52.
                (c, Script::Super) => self.symbol(line, shifted(c, "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁻⁼⁽⁾")),
                (c, Script::Sub) => self.symbol(line, shifted(c, "₀₁₂₃₄₅₆₇₈₉₊₋₋₌₍₎")),
                (c, Script::Normal) => self.symbol(line, c),
            }
        }
    }

    /// Characters that only Hangul's own fonts can draw.
    fn symbol(&mut self, line: &mut String, c: char) {
        match c {
            // Numbers in a square. 1 to 3 were compared with a printed page.
            '\u{f02b1}'..='\u{f02b9}' => {
                line.push('[');
                line.extend(char::from_digit(c as u32 - 0xf02b0, 10));
                line.push(']');
            }
            '\u{f0854}' => line.push('『'),
            '\u{f0855}' => line.push('』'),
            '\u{e000}'..='\u{f8ff}' | '\u{f0000}'.. => {
                self.cautions.add(Caution::PrivateSymbol, 1);
                line.push(c);
            }
            _ => line.push(c),
        }
    }
}

/// The small form of a digit or a sign, or the character itself.
fn shifted(c: char, small: &str) -> char {
    "0123456789+-−=()".chars().zip(small.chars()).find(|(from, _)| *from == c).map_or(c, |(_, to)| to)
}
