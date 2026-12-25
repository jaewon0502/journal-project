//! The words of a text, for finding sources about the same subject.

use crate::study::is_measured;
use journal_source::js::{Caps, length, nfkc, visible};
use journal_source::names::{Form, Name};
use journal_source::re;
use std::collections::HashSet;

/// The words of a text, in order, each once.
#[derive(Default)]
pub(crate) struct Terms {
    pub ordered: Vec<String>,
    known: HashSet<String>,
    /// The text in small letters.
    text: String,
}

/// A word to look for in other texts, and the name that it is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wanted<'w> {
    pub word: &'w str,
    pub name: Option<Name>,
}

impl<'w> Wanted<'w> {
    /// A word that stands alone, such as one of a title.
    pub fn new(word: &'w str) -> Self {
        Self { word, name: Name::of(word, &[]) }
    }
    /// Whether both are forms of one name.
    pub fn is_same(&self, other: &Self) -> bool {
        self.name.zip(other.name).is_some_and(|(a, b)| a.is_same(&b))
    }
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
    /// The words with the names that they are in this text.
    pub fn wanted(&self) -> Vec<Wanted<'_>> {
        let name = |word: &str| Name::of(word, &[&self.text]);
        self.ordered.iter().map(|word| Wanted { word, name: name(word) }).collect()
    }
    /// The other form of the name that the text has instead of the word.
    pub fn other_form(&self, wanted: &Wanted) -> Option<Form> {
        let name = wanted.name.filter(|_| !self.has(wanted.word))?;
        // Words that were read without their surface have lost the 도 of 전라북도.
        let has_stem = |form: &str| form.strip_suffix('도').is_some_and(|stem| self.has(stem));
        name.printed_in(&self.text, |form| self.has(form)).or_else(|| name.printed_in(&self.text, has_stem))
    }
    /// Whether the text has the word or another form of its name.
    pub fn finds(&self, wanted: &Wanted) -> bool {
        self.has(wanted.word) || self.other_form(wanted).is_some()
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
    let text = if is_measured() { text.into() } else { visible(text) };
    let text = nfkc(&text).to_lowercase();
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
    result.text = text;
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

    #[test]
    fn a_name_is_known_in_its_other_forms() {
        let source = terms("전북특별자치도와 서울시의 조사, 제주 관광", true);
        let other = |word: &str| source.other_form(&Wanted::new(word)).map(|form| form.to_string());
        assert_eq!(other("서울").as_deref(), Some("서울시"));
        assert_eq!(other("전라북").as_deref(), Some("전북특별자치도"));
        // The form that the text prints, not the 제주도 that would share its stem.
        assert_eq!(other("제주특별자치").as_deref(), Some("제주"));
        assert!(other("서울시").is_none() && source.finds(&Wanted::new("서울시")));
        assert!(!source.finds(&Wanted::new("부산")) && !source.finds(&Wanted::new("도서관")));
        // The words of a passage come without their surface.
        assert!(terms("전라북도 조사", false).finds(&Wanted::new("전북특별자치도")));
    }

    #[test]
    fn a_name_is_read_with_the_words_around_it() {
        let name = |text: &str, word: &str| {
            let text = terms(text, false);
            text.wanted().into_iter().find(|wanted| wanted.word == word).unwrap().name
        };
        assert!(name("노동부 장관", "노동부").is_some() && name("미국 노동부 장관", "노동부").is_none());
        assert!(name("개인정보 보호위원회 처분", "보호위원회").is_some());
        assert!(name("청소년 보호위원회 처분", "보호위원회").is_none());
    }
}
