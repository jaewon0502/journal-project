//! The words of a text and the forms they match.

use crate::js::{length, nfkc};
use crate::re;
use std::collections::HashSet;
use std::sync::LazyLock;

pub(super) static STOP: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    "그리고 그러나 하지만 이에 대해 대한 이번 지난 관련 기자 기사 있다 있는 했다 밝혔다 따르면 하는 한다 것을 사실 발언 주장 말했다 대한 해당 이다 또한 the and said that this for"
        .split(' ')
        .collect()
});

pub(super) const STATISTICAL_LABELS: [(&str, &str); 2] = [("남성", "남자"), ("여성", "여자")];

/// A distinct word: its key (the stem when it has two or more letters) and the
/// forms it can match. Indexing the word as written as well as its stem lets
/// 전문가 match 전문가는 and 어린이가 match 어린이, while the word is still scored once.
pub(crate) struct Term {
    pub key: String,
    pub forms: Vec<String>,
}

pub(crate) fn terms(text: &str) -> Vec<Term> {
    let particle = re!(
        r"(으로부터|에서는|으로는|에서|에게|부터|까지|보다|으로|에는|에도|와의|의|은|는|이|가|을|를|와|과|에|도|로)$"
    );
    // Keep magnitude and unit on the number: 27억 and 27만 must not both become 27,
    // and 21%포인트, 21%p and 1,000 must match their other spellings.
    let text = nfkc(text).to_lowercase();
    let text = re!(r"(\d),(?=\d{3}(?!\d))").replace_all(&text, |d| d.get(1).unwrap_or_default().into());
    let text = re!(r"(?:%|퍼센트)\s*포인트").replace_all(&text, |_| "%p".into());
    let text =
        re!(r"(\d)\s*(?:퍼센트|%)").replace_all(&text, |d| format!("{}%", d.get(1).unwrap_or_default()));
    let text = text.replace('−', "-");
    let words = re!(r"(?:(?<![\d.])-)?[0-9]+(?:\.[0-9]+)?(?:%p?|[천만억조])?|[\p{L}]+").match_all(&text);
    let mut out: Vec<Term> = vec![];
    let mut seen = HashSet::new();
    for word in words {
        let word = word.all();
        if STOP.contains(word) {
            continue;
        }
        let stem = particle.exec(word).map_or(word, |end| &word[..end.start()]);
        let key = if length(stem) >= 2 { stem } else { word };
        if (length(key) < 2 && !key.starts_with(|c: char| c.is_ascii_digit()))
            || STOP.contains(key)
            || !seen.insert(key.to_owned())
        {
            continue;
        }
        let mut forms = vec![key.to_owned()];
        if word != key {
            forms.push(word.to_owned());
        }
        if let Some((_, label)) = STATISTICAL_LABELS.iter().find(|(name, _)| *name == key) {
            forms.push((*label).to_owned());
        }
        if re!(r"^[가-힣]{2,}(자수|인수|건수)$").test(key) {
            let mut short = key.to_owned();
            short.pop();
            if !forms.contains(&short) {
                forms.push(short);
            }
        }
        out.push(Term { key: key.to_owned(), forms });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forms(text: &str) -> Vec<Vec<String>> {
        terms(text).into_iter().map(|term| term.forms).collect()
    }

    #[test]
    fn a_word_matches_with_and_without_its_particle() {
        assert_eq!(forms("전문가는 물가"), [vec!["전문가", "전문가는"], vec!["물가"]]);
        assert_eq!(forms("여성 취업자수"), [vec!["여성", "여자"], vec!["취업자수", "취업자"]]);
        assert_eq!(forms("그리고 도서관 도서관은"), [["도서관"]]);
    }

    #[test]
    fn numbers_share_one_spelling() {
        assert_eq!(forms("1,000명 21 % 포인트 27억"), [["1000"], ["21%p"], ["27억"]]);
        assert_eq!(forms("−3.5% 10-20"), [["-3.5%"], ["10"], ["20"]]);
    }
}
