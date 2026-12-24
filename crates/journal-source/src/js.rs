//! String and regular expression helpers with JavaScript semantics.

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

/// JavaScript `\s`, which includes the byte order mark and excludes U+0085.
pub fn is_space(c: char) -> bool {
    c == '\u{feff}' || (c != '\u{85}' && c.is_whitespace())
}

/// `text.trim()`.
pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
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
    fn spaces_match_the_javascript_set() {
        assert_eq!(trim("\u{feff}\u{3000} 값\u{a0}\n"), "값");
        assert_eq!(trim("\u{85}값"), "\u{85}값");
        assert!(re!(r"^\s$").test("\u{feff}"));
        assert!(!re!(r"^\s$").test("\u{85}"));
        assert!(!re!(r"\d").test("٣"));
    }

    #[test]
    fn replaces_and_escapes() {
        assert_eq!(re!(r"(\d)년").replace_all("1년 2년", |c| format!("{}y", c.get(1).unwrap())), "1y 2y");
        assert_eq!(re!(r"\d").replace_first("12", |_| "x".into()), "x2");
        assert!(Re::new(&format!("^{}$", escape("a(b).c/[1]")), "u").test("a(b).c/[1]"));
    }
}
