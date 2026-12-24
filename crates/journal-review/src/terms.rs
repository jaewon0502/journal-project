//! The words of a text, for finding sources about the same subject.

use journal_source::js::{Caps, length, nfkc};
use journal_source::re;
use std::collections::HashSet;

/// The words of a text, in order, each once.
#[derive(Default)]
pub(crate) struct Terms {
    pub ordered: Vec<String>,
    known: HashSet<String>,
}

impl Terms {
    fn add(&mut self, word: &str) {
        if self.known.insert(word.to_owned()) {
            self.ordered.push(word.to_owned());
        }
    }
    pub fn has(&self, word: &str) -> bool {
        self.known.contains(word)
    }
}

/// Read the words without their particles and endings, and also as written if `include_surface` is set.
pub(crate) fn terms(text: &str, include_surface: bool) -> Terms {
    const STOP_WORDS: [&str; 14] = [
        "했다",
        "한다",
        "됐다",
        "이다",
        "있다",
        "없다",
        "대한",
        "대해",
        "이번",
        "것이다",
        "the",
        "and",
        "of",
        "to",
    ];
    let text = nfkc(text).to_lowercase();
    let mut result = Terms::default();
    let word = re!(r"[\p{L}\p{N}]+(?:[.,]\d+)?[%％]?");
    // A stem starts at the first letter of its run. The search need not try the others.
    let particle = re!(
        r"(?<![가-힣])([가-힣]{2,}?)(?:에서는|에서|으로|에게|에는|보다|까지|부터|의|을|를|가|이|는|은|에|와|과|도|로)$"
    );
    let ending = re!(r"(?<![가-힣])([가-힣]{2,}?)(?:했다는|했으며|했다|한다|하는|됐다|되는|된|한)$");
    let stem = |m: &Caps| m.get(1).unwrap_or_default().to_owned();
    for token in word.match_all(&text) {
        let word = ending.replace_first(&particle.replace_first(token.all(), stem), stem);
        if (length(&word) < 2 && !has_digit(&word)) || STOP_WORDS.contains(&word.as_str()) {
            continue;
        }
        result.add(&word);
        if include_surface {
            result.add(token.all());
        }
    }
    result
}

pub(crate) fn has_digit(text: &str) -> bool {
    text.contains(|c: char| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particles_and_endings_are_removed_once() {
        assert_eq!(terms("의회는 예산을 삭감했다. 의회가 했다", false).ordered, ["의회", "예산", "삭감"]);
        assert_eq!(terms("의회는", true).ordered, ["의회", "의회는"]);
    }

    #[test]
    fn a_long_unbroken_run_takes_linear_time() {
        let run = "가".repeat(50_000);
        assert_eq!(terms(&(run.clone() + "는"), false).ordered, [run]);
    }

    #[test]
    fn a_figure_keeps_its_fraction_and_percent_sign() {
        assert_eq!(terms("５.５% 3 가", false).ordered, ["5.5%", "3"]);
    }
}
