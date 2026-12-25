//! String and regular expression helpers with JavaScript semantics.

use std::borrow::Cow;
use std::ops::Range;
use unicode_normalization::UnicodeNormalization;

/// A lazily compiled ECMAScript pattern: `re!(r"\d+", "u")`.
#[macro_export]
macro_rules! re {
    ($pattern:expr, $flags:expr) => {{
        static RE: std::sync::LazyLock<$crate::js::Re> =
            std::sync::LazyLock::new(|| $crate::js::Re::new(&$pattern, $flags));
        &*RE
    }};
    ($pattern:expr) => {
        $crate::re!($pattern, "u")
    };
}

pub struct Re(regress::Regex);

/// One match. Offsets are byte offsets into the searched text.
#[derive(Clone)]
pub struct Caps<'t> {
    text: &'t str,
    found: regress::Match,
}

impl<'t> Caps<'t> {
    pub fn start(&self) -> usize {
        self.found.start()
    }
    pub fn end(&self) -> usize {
        self.found.end()
    }
    /// `match[0]`.
    pub fn all(&self) -> &'t str {
        &self.text[self.found.range()]
    }
    /// `match[i]`, with `None` for `undefined`.
    pub fn get(&self, i: usize) -> Option<&'t str> {
        self.range(i).map(|r| &self.text[r])
    }
    pub fn range(&self, i: usize) -> Option<Range<usize>> {
        self.found.group(i)
    }
    /// The text after the match.
    pub fn rest(&self) -> &'t str {
        &self.text[self.end()..]
    }
}

impl Re {
    /// Panics on an invalid pattern: patterns are fixed or built from escaped text.
    pub fn new(pattern: &str, flags: &str) -> Self {
        let flags: String = flags.chars().filter(|c| *c != 'g').collect();
        match regress::Regex::with_flags(pattern, flags.as_str()) {
            Ok(regex) => Self(regex),
            Err(error) => panic!("invalid pattern {pattern:?}: {error}"),
        }
    }
    pub fn test(&self, text: &str) -> bool {
        self.0.find(text).is_some()
    }
    /// `regex.exec(text)` for a pattern without the `g` flag.
    pub fn exec<'t>(&self, text: &'t str) -> Option<Caps<'t>> {
        self.0.find(text).map(|found| Caps { text, found })
    }
    /// `text.matchAll(regex)`.
    pub fn match_all<'t>(&self, text: &'t str) -> Vec<Caps<'t>> {
        self.0.find_iter(text).map(|found| Caps { text, found }).collect()
    }
    /// `text.replace(regex, fn)` with the `g` flag.
    pub fn replace_all(&self, text: &str, mut with: impl FnMut(&Caps) -> String) -> String {
        let (mut out, mut last) = (String::with_capacity(text.len()), 0);
        for caps in self.match_all(text) {
            out.push_str(&text[last..caps.start()]);
            out.push_str(&with(&caps));
            last = caps.end();
        }
        out.push_str(&text[last..]);
        out
    }
    /// `text.replace(regex, fn)` without the `g` flag.
    pub fn replace_first(&self, text: &str, with: impl FnOnce(&Caps) -> String) -> String {
        match self.exec(text) {
            Some(c) => format!("{}{}{}", &text[..c.start()], with(&c), c.rest()),
            None => text.to_owned(),
        }
    }
    /// `text.replace(regex, '')` with the `g` flag.
    pub fn remove_all(&self, text: &str) -> String {
        self.replace_all(text, |_| String::new())
    }
    /// `text.replace(regex, '')` without the `g` flag.
    pub fn remove_first(&self, text: &str) -> String {
        self.replace_first(text, |_| String::new())
    }
    /// `text.split(regex)`. Captured groups are not spliced into the result, so
    /// use non-capturing groups in split patterns.
    pub fn split<'t>(&self, text: &'t str) -> Vec<&'t str> {
        if text.is_empty() {
            return if self.test(text) { vec![] } else { vec![text] };
        }
        let (mut out, mut from, mut at) = (Vec::new(), 0, 0);
        while at < text.len() {
            let Some(found) = self.0.find_from(text, at).next() else { break };
            if found.start() >= text.len() {
                break;
            }
            if found.end() == from {
                at = next_char(text, found.start().max(at));
                continue;
            }
            // An empty match behind the cursor cannot split at the same place twice.
            out.push(&text[from..found.start()]);
            from = found.end();
            at = from;
        }
        out.push(&text[from..]);
        out
    }
}

fn next_char(text: &str, at: usize) -> usize {
    at + text[at..].chars().next().map_or(1, char::len_utf8)
}

/// Escape text for use inside a pattern with the `u` flag.
pub fn escape(text: &str) -> String {
    text.chars().fold(String::new(), |mut out, c| {
        if "\\^$.*+?()[]{}|/".contains(c) {
            out.push('\\');
        }
        out.push(c);
        out
    })
}

/// `text.normalize('NFKC')`.
pub fn nfkc(text: &str) -> String {
    text.nfkc().collect()
}

/// `text.normalize('NFC')`.
pub fn nfc(text: &str) -> String {
    text.nfc().collect()
}

/// The text in NFKC without spaces.
pub fn compact(text: &str) -> String {
    nfkc(text).replace(is_space, "")
}

/// JavaScript `\s`, which includes the byte order mark and excludes U+0085.
pub fn is_space(c: char) -> bool {
    c == '\u{feff}' || (c != '\u{85}' && c.is_whitespace())
}

/// A character that nobody sees and that web pages leave inside words and on empty lines: zero-width
/// spaces and joiners, the soft hyphen and the byte order mark.
pub fn is_invisible(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{ad}' | '\u{feff}')
}

/// The text without invisible characters, for comparing words.
pub fn visible(text: &str) -> Cow<'_, str> {
    if text.contains(is_invisible) { text.replace(is_invisible, "").into() } else { text.into() }
}

/// `text.trim()`.
pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// `text.trimStart()`.
pub fn trim_start(text: &str) -> &str {
    text.trim_start_matches(is_space)
}

/// `text.trimEnd()`.
pub fn trim_end(text: &str) -> &str {
    text.trim_end_matches(is_space)
}

/// The order of `<` and `sort()`, by UTF-16 code unit. Emoji sort before U+E000.
pub fn compare(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `text.length`: UTF-16 code units.
pub fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// `text.slice(Math.max(0, at - units), at)` for a byte offset `at`. A
/// character split by the limit is left out.
pub fn before(text: &str, at: usize, units: usize) -> &str {
    let mut left = units;
    let start = text[..at]
        .char_indices()
        .rev()
        .take_while(|(_, c)| left.checked_sub(c.len_utf16()).inspect(|n| left = *n).is_some())
        .last()
        .map_or(at, |(i, _)| i);
    &text[start..at]
}

/// `text.slice(at, at + units)` for a byte offset `at`.
pub fn after(text: &str, at: usize, units: usize) -> &str {
    let mut left = units;
    let end = text[at..]
        .char_indices()
        .take_while(|(_, c)| left.checked_sub(c.len_utf16()).inspect(|n| left = *n).is_some())
        .last()
        .map_or(at, |(i, c)| at + i + c.len_utf8());
    &text[at..end]
}

/// `10 ** -decimals`. Parsing rounds correctly on every platform, unlike `powi`.
pub fn decimal_step(decimals: usize) -> f64 {
    format!("1e-{decimals}").parse().unwrap_or(0.0)
}

/// `Math.log(x)` for a normal positive `x`.
///
/// A sum of logarithms orders passages, so the last bit matters. The platform
/// function differs between native and WebAssembly builds. This is the fdlibm
/// algorithm of V8 (`base::ieee754::log`).
#[allow(clippy::excessive_precision)]
pub fn ln(x: f64) -> f64 {
    const LN2_HI: f64 = 6.93147180369123816490e-01;
    const LN2_LO: f64 = 1.90821492927058770002e-10;
    const LG: [f64; 7] = [
        6.666666666666735130e-01,
        3.999999999940941908e-01,
        2.857142874366239149e-01,
        2.222219843214978396e-01,
        1.818357216161805012e-01,
        1.531383769920937332e-01,
        1.479819860511658591e-01,
    ];
    let bits = x.to_bits();
    let exponent = (bits >> 52) as i32 - 1023;
    let high = (bits >> 32) as i32 & 0x000f_ffff;
    // Scale x to between sqrt(2)/2 and sqrt(2).
    let carry = (high + 0x95f64) & 0x10_0000;
    let top = (high | (carry ^ 0x3ff0_0000)) as u64;
    let k = f64::from(exponent + (carry >> 20));
    let f = f64::from_bits(top << 32 | (bits & 0xffff_ffff)) - 1.0;
    if (0x000f_ffff & (2 + high)) < 3 {
        if f == 0.0 {
            return if k == 0.0 { 0.0 } else { k * LN2_HI + k * LN2_LO };
        }
        let r = f * f * (0.5 - 0.33333333333333333 * f);
        return if k == 0.0 { f - r } else { k * LN2_HI - ((r - k * LN2_LO) - f) };
    }
    let s = f / (2.0 + f);
    let z = s * s;
    let w = z * z;
    let even = w * (LG[1] + w * (LG[3] + w * LG[5]));
    let odd = z * (LG[0] + w * (LG[2] + w * (LG[4] + w * LG[6])));
    let r = odd + even;
    if (high - 0x6147a) | (0x6b851 - high) > 0 {
        let half = 0.5 * f * f;
        if k == 0.0 {
            f - (half - s * (half + r))
        } else {
            k * LN2_HI - ((half - (s * (half + r) + k * LN2_LO)) - f)
        }
    } else if k == 0.0 {
        f - s * (f - r)
    } else {
        k * LN2_HI - ((s * (f - r) - k * LN2_LO) - f)
    }
}

/// The item of a list with exactly one.
pub fn only<T>(items: impl IntoIterator<Item = T>) -> Option<T> {
    let mut items = items.into_iter();
    items.next().filter(|_| items.next().is_none())
}

/// `[...new Set(items)]`: the first of each value, in order.
pub fn unique<T: PartialEq>(items: impl IntoIterator<Item = T>) -> Vec<T> {
    items.into_iter().fold(Vec::new(), |mut out, item| {
        if !out.contains(&item) {
            out.push(item);
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logarithms_have_the_bits_of_chrome() {
        // Fused multiply-add gives other last bits for the first five.
        for (ratio, bits) in [
            (14.0, 0x4005_1cca_16d7_bba7),
            (16.0 / 13.0, 0x3fca_93ed_3c8a_d9e6),
            (19.0 / 15.0, 0x3fce_41fc_cb76_b0d6),
            (22.0 / 17.0, 0x3fd0_8045_aa1a_326e),
            (23.0 / 7.0, 0x3ff3_0889_4d71_0d88),
            (1.0, 0),
            (1.5, 0x3fd9_f323_ecbf_984c),
            (2.0, 0x3fe6_2e42_fefa_39ef),
            (1e6, 0x402b_a18a_998f_ffa0),
        ] {
            assert_eq!(ln(ratio).to_bits(), bits, "{ratio}");
        }
    }

    #[test]
    fn one_item_is_not_the_first_of_several() {
        assert_eq!(only([7]), Some(7));
        assert_eq!(only([7, 7]), None);
        assert_eq!(only::<u8>([]), None);
    }

    #[test]
    fn removes_matches_and_spaces() {
        assert_eq!(re!(r"\d").remove_all("1가2"), "가");
        assert_eq!(re!(r"\d").remove_first("1가2"), "가2");
        assert_eq!(compact("１5세\u{3000}이상 "), "15세이상");
    }

    #[test]
    fn split_follows_javascript() {
        let lines = |t| re!(r"\r\n|[\r\n]").split(t);
        assert_eq!(lines("a\r\nb\n\nc"), ["a", "b", "", "c"]);
        assert_eq!(lines("\na\n"), ["", "a", ""]);
        assert_eq!(lines(""), [""]);
        assert_eq!(re!(r"\s*").split("a b  c"), ["a", "b", "c"]);
        assert_eq!(re!(r"").split("가나"), ["가", "나"]);
        assert!(re!(r"").split("").is_empty());
        // The lookbehind sees text before the previous split.
        assert_eq!(re!(r"(?<=이고)\s+").split("갑이고 을 병"), ["갑이고", "을 병"]);
        assert_eq!(re!(r"[.](?!\d)").split("1.5조. 끝."), ["1.5조", " 끝", ""]);
    }

    #[test]
    fn slices_count_utf16_units() {
        assert_eq!(length("가a😀"), 4);
        assert_eq!(before("가나다라", "가나다".len(), 2), "나다");
        assert_eq!(before("가나", "가".len(), 10), "가");
        assert_eq!(after("가나다라", "가".len(), 2), "나다");
        assert_eq!(after("가😀나", "가".len(), 1), "");
    }

    #[test]
    fn decimal_steps_round_like_javascript() {
        assert_eq!(decimal_step(0), 1.0);
        // `powi` gives a neighbour of this number.
        assert_eq!(decimal_step(23).to_bits(), 1e-23_f64.to_bits());
        assert_eq!(decimal_step(400), 0.0);
    }

    #[test]
    fn spaces_match_the_javascript_set() {
        assert_eq!(trim("\u{feff}\u{3000} 값\u{a0}\n"), "값");
        assert_eq!(trim("\u{85}값"), "\u{85}값");
        assert_eq!(trim_start(" 값 "), "값 ");
        assert_eq!(trim_end(" 값 "), " 값");
        assert!(re!(r"^\s$").test("\u{feff}"));
        assert!(!re!(r"^\s$").test("\u{85}"));
        assert!(!re!(r"\d").test("٣"));
    }

    #[test]
    fn text_sorts_by_utf16_code_unit() {
        let mut ids = ["\u{ffee}", "😀", "가", "b", "B"];
        ids.sort_by(|a, b| compare(a, b));
        assert_eq!(ids, ["B", "b", "가", "😀", "\u{ffee}"]);
    }

    #[test]
    fn replaces_and_escapes() {
        assert_eq!(re!(r"(\d)년").replace_all("1년 2년", |c| format!("{}y", c.get(1).unwrap())), "1y 2y");
        assert_eq!(re!(r"\d").replace_first("12", |_| "x".into()), "x2");
        assert!(Re::new(&format!("^{}$", escape("a(b).c/[1]")), "u").test("a(b).c/[1]"));
    }
}
