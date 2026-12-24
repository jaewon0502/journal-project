//! Splits a narrator's own assertion from the reported speech beside it.

use super::OpenQuotes;
use crate::wording::{PAST, attributed};
use journal_source::js::trim_end;
use journal_source::re;
use std::ops::Range;

/// The words of a clause that carry a subject or topic particle.
pub(crate) fn subjects_of(clause: &str) -> Vec<String> {
    let punctuation = re!(r#"^[“"‘'「『(]+|[,，]$"#);
    let marked = re!(r"[가-힣](?:은|는|이|가)$");
    // Adnominal forms (같은 · 많은 · 시행되는) and nouns ending in 이/가 (추가 · 국가 · 어린이)
    // are not subjects.
    let other_words = re!(
        r"^(?:같|많|적|높|낮|작|좋|넓|깊|않|받|맡|늦|짧|옳|젊)은$|(?:하|되|있|없|않|오)는$|^(?:추가|국가|물가|평가|대가|작가|전문가|원가|단가|증가|참가|부가|주가|어린이|아이|사이|차이|높이|길이|넓이|깊이|같이|많이)$"
    );
    let words = re!(r"\s+").split(clause).into_iter();
    words
        .map(|word| punctuation.replace_all(word, |_| String::new()))
        .filter(|word| marked.test(word) && !other_words.test(word))
        .collect()
}

/// The byte ranges of the clauses to review separately.
///
/// A transcript cannot verify a narrator's independent assertion in a neighbouring clause.
/// Split only outside quotations, at a coordinated predicate followed by a new explicit subject.
/// In indirect speech ("A는 B가 X했고 C가 Y했다고 주장했다") the left clause belongs to the
/// reported claim. A clause that is not itself reported speech is split off only when
///  - it has a single subject (no embedded "B가" after the speaker), and
///  - the next clause is speech of its own: a direct quotation, or a topic-marked speaker
///    ("시장은 …라고 밝혔다"), and
///  - it does not open with the speaker topic while the next clause has a new 이/가 subject
///    ("김 의원은 시장과 면담한 뒤 취재진이 묻자 …" is one speaker's sentence).
///  - a direct speaker on the right ("…했고 시장이 “…”고 반발했다") may follow a topic.
///
/// A sentence reported as a whole (검찰에 따르면 … / …했다고 검찰은 밝혔다) is never split.
pub(super) fn split_reported_clauses(text: &str) -> Vec<Range<usize>> {
    let reported_whole = re!(
        r"^(?:\S+\s+){0,2}?\S*에\s*(?:따르면|의하면)\s|(?:다|라)고\s+(?:\S+\s)?\S+(?:은|는|이|가)\s+(?:\S+\s+)?\S*(?:밝|말|전|주장|설명|강조|발표|덧붙|확인|보도|지적)(?:했|혔|였)다"
    );
    if !attributed().test(text) || reported_whole.test(text) {
        let whole = 0..text.len();
        return vec![whole];
    }
    let connective = re!(format!(
        r"(?:[{}](?:고|으며|지만|으나|는데도?)|(?<=[가-힣])(?:하자|되자)|(?<=[가-힣])[한된]\s+(?:뒤|후)|(?:[한된난진른던힌인]|있는|없는)\s+(?:가운데|상황에서))[,，]?\s+",
        *PAST
    ));
    // Lazy: the first subject-marked word after the connective (의회는, not 의회는 절차가).
    let subject =
        re!(r#"^(?:[^\s“”"‘’「」『』]{1,20}\s+){0,3}?[^\s“”"‘’「」『』]+(?:은|는|이|가|측도|측은)\s+"#);
    let topic = re!(r"(?:은|는|측은)\s+$");
    let quote_inside_a_report = re!(r#"[”"’](?:이?라고|고)\s+[^“”"]*(?:다|라)고\s"#);
    let (mut chunks, mut quotes, mut cursor) = (vec![], OpenQuotes::default(), 0);
    let mut chars = text.char_indices().peekable();
    for found in connective.match_all(text) {
        let end = found.end();
        while let Some((_, ch)) = chars.next_if(|(at, _)| *at < end) {
            quotes.read(ch);
        }
        if !quotes.is_empty() {
            continue;
        }
        let rest = &text[end..];
        let Some(head) = subject.exec(rest) else { continue };
        let left = trim_end(&text[cursor..end]);
        let subjects = subjects_of(left);
        let left_topic = subjects.first().is_some_and(|first| first.ends_with(['은', '는']));
        let right_topic = topic.test(head.all());
        // "시장이 “…”고 반발했다": the new subject speaks directly, with no further report layer.
        let direct_speaker = head.rest().starts_with(['“', '"', '‘']) && !quote_inside_a_report.test(rest);
        if left_topic && !right_topic && !direct_speaker {
            continue;
        }
        let next_is_speech =
            rest.contains(['“', '"', '‘', '「', '『']) || (right_topic && attributed().test(rest));
        if !attributed().test(left) && (subjects.len() > 1 || !next_is_speech) {
            continue;
        }
        chunks.push(cursor..cursor + left.len());
        cursor = end;
    }
    chunks.push(cursor..text.len());
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clauses(text: &str) -> Vec<&str> {
        split_reported_clauses(text).into_iter().map(|range| &text[range]).collect()
    }

    #[test]
    fn an_assertion_before_a_direct_quotation_stands_alone() {
        assert_eq!(
            clauses("의회가 예산을 삭감했고 시장이 “부당하다”고 반발했다."),
            ["의회가 예산을 삭감했고", "시장이 “부당하다”고 반발했다."]
        );
    }

    #[test]
    fn a_reported_sentence_stays_whole() {
        for text in [
            "김 의원은 의회가 예산을 삭감했고 시장이 반발했다고 주장했다.",
            "검찰에 따르면 의회가 예산을 삭감했고 시장은 “부당하다”고 했다.",
            "의회가 예산을 삭감했고 시장이 사업을 줄였다.",
        ] {
            assert_eq!(clauses(text), [text]);
        }
    }

    #[test]
    fn adnominal_forms_are_not_subjects() {
        assert_eq!(subjects_of("“의회가 많은 추가 예산을 어린이 사업에 쓴 시장은,"), ["의회가", "시장은"]);
    }
}
