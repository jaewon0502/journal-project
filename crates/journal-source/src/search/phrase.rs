//! Passages found with a phrase in the words of the source.

use super::WITH_CONTEXT;
use super::answer::{Answer, Marked, Passage, PhraseLabel, PhraseMatch, PhrasePassage, PhraseSearch, Reader};
use crate::finder::{Hit, Options, find, phrase_without_publisher_tag, terms};
use crate::js::{trim, unique};
use crate::re;
use crate::trend::State;

/// Connecting words, which say nothing about the topic of a phrase.
const STOP: &str = "a an the and or as at by for from in into of on to with about that this these those it its their there is are was were be been being has have had do does did will would could can may might should he her his she they them my our who which when where how why according said says reported";

/// Add the passages that a phrase in the words of the source finds. The article
/// search stays intact: a word match does not settle a claim or a quotation.
pub fn with_source_phrase<'t>(
    document: &'t str,
    article_query: &str,
    source_phrase: &str,
    mut answer: Answer<'t>,
    keep_publisher_tag: bool,
) -> Answer<'t> {
    let phrase = trim(source_phrase);
    if phrase.is_empty() || phrase == trim(article_query) {
        return answer;
    }
    let Some(known) = plain_hits(&answer) else {
        answer.phrase_search = Some(PhraseSearch::Structured);
        return answer;
    };
    let stripped = phrase_without_publisher_tag(article_query, phrase);
    if stripped != phrase {
        answer.phrase_label = Some(if keep_publisher_tag {
            PhraseLabel::PhraseLabelIncluded(Marked)
        } else {
            PhraseLabel::PhraseLabelOmitted(Marked)
        });
    }
    let hits = find_phrase(document, if keep_publisher_tag { phrase } else { stripped }, article_query);
    if hits.is_empty() {
        answer.phrase_search = Some(PhraseSearch::NoMatch);
        return answer;
    }
    answer.passages = merge(&hits, &known).into_iter().map(Passage::Phrase).collect();
    answer.phrase_search = Some(PhraseSearch::Matched);
    answer
}

/// The hits of an answer whose scope no reader fixed.
fn plain_hits<'t>(answer: &Answer<'t>) -> Option<Vec<Hit<'t>>> {
    let is_empty = |message: Option<&str>| message.is_none_or(str::is_empty);
    // A choice of clauses shows in the notice that comes with it.
    let fixes_scope = |reader: &Reader| !matches!(reader, Reader::ReserveUseChoice(_));
    let is_plain = answer.state == State::Ordinary
        && !answer.reader.as_ref().is_some_and(fixes_scope)
        && is_empty(answer.gap.message())
        && is_empty(answer.notice.as_deref());
    let hit = |passage: &Passage<'t>| match passage {
        Passage::Hit(hit) if is_plain && hit.is_plain() => Some(hit.clone()),
        _ => None,
    };
    answer.passages.iter().map(hit).collect::<Option<_>>().filter(|_| is_plain)
}

fn find_phrase<'t>(document: &'t str, phrase: &str, article_query: &str) -> Vec<Hit<'t>> {
    let is_stop = |word: &String| STOP.split(' ').any(|stop| stop == word);
    let words: Vec<String> =
        terms(phrase).into_iter().map(|term| term.key).filter(|word| !is_stop(word)).collect();
    // A year or a common connecting word alone cannot add a second candidate.
    let is_topic = |word: &&String| {
        re!(r"\p{L}").test(word) && !re!(r"^[-\d]").test(word) && !re!(r"^(?:not|no|never)$").test(word)
    };
    let topics: Vec<String> = words.iter().filter(is_topic).cloned().collect();
    if topics.is_empty() {
        return vec![];
    }
    // The joined keys have lost the 차 of 제2차 대전, and only the article may say 경기 광주시.
    let names_in = [phrase, article_query];
    let options = Options { require_any_term: Some(&topics), names_in: &names_in, ..WITH_CONTEXT };
    find(document, &words.join(" "), options)
}

/// The hits of the phrase and then the known ones, each paragraph once.
fn merge<'t>(hits: &[Hit<'t>], known: &[Hit<'t>]) -> Vec<PhrasePassage<'t>> {
    // Keep adjacent results of the same search together. Splitting them could
    // push a required second or third paragraph out of the first three results.
    let paragraphs = unique(hits.iter().chain(known).map(|hit| hit.row.paragraph));
    let passage = |paragraph| {
        let is_same = |hit: &&Hit| hit.row.paragraph == paragraph;
        let (hit, phrase_match) = match (known.iter().rfind(is_same), hits.iter().find(is_same)) {
            (Some(known), Some(hit)) => {
                let matched = unique(known.matched.iter().chain(&hit.matched).cloned());
                let names = unique(known.names.iter().chain(&hit.names).cloned());
                (Hit { matched, names, ..known.clone() }, PhraseMatch::Both)
            }
            (Some(known), None) => (known.clone(), PhraseMatch::Article),
            (None, hit) => (Hit { wrapped_opening: None, ..hit?.clone() }, PhraseMatch::Phrase),
        };
        Some(PhrasePassage { hit, phrase_match })
    };
    paragraphs.into_iter().filter_map(passage).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::{Gap, search};

    const DOCUMENT: &str = "도서관 운영 경비는 3억 원이다.\nThe library operating expenses were 300 million won.\n보수 성향 신문 독자 조사";
    const QUERY: &str = "[보수 성향 신문] 도서관 운영 경비는 3억 원이다.";

    fn matches(phrase: &str) -> (Option<PhraseSearch>, Vec<(usize, PhraseMatch)>) {
        let answer = with_source_phrase(DOCUMENT, QUERY, phrase, search(DOCUMENT, QUERY, "", None), false);
        let found = |passage: &Passage| match passage {
            Passage::Phrase(found) => Some((found.hit.row.paragraph, found.phrase_match)),
            _ => None,
        };
        (answer.phrase_search, answer.passages.iter().filter_map(found).collect())
    }

    #[test]
    fn hits_of_the_phrase_come_before_those_of_the_article() {
        let (state, found) = matches("library operating expenses");
        assert_eq!(state, Some(PhraseSearch::Matched));
        assert_eq!(found, [(2, PhraseMatch::Phrase), (1, PhraseMatch::Article)]);
        assert_eq!(matches("도서관 운영").1, [(1, PhraseMatch::Both)]);
    }

    #[test]
    fn a_year_or_connecting_words_find_nothing() {
        assert_eq!(matches("according to 300").0, Some(PhraseSearch::NoMatch));
        assert_eq!(matches(" ").0, None);
        assert_eq!(matches(QUERY).0, None);
    }

    #[test]
    fn a_reader_that_fixed_the_scope_stays_alone() {
        let mut answer = search(DOCUMENT, QUERY, "", None);
        answer.gap = Gap::Found("확인".into());
        let kept = with_source_phrase(DOCUMENT, QUERY, "library", answer.clone(), false);
        assert_eq!((kept.phrase_search, &kept.passages), (Some(PhraseSearch::Structured), &answer.passages));
    }

    #[test]
    fn a_tag_of_the_publisher_is_reported() {
        let phrase = "[보수 성향 신문] 도서관 이용자는 줄었다";
        let label = |keep| {
            with_source_phrase(DOCUMENT, QUERY, phrase, search(DOCUMENT, QUERY, "", None), keep).phrase_label
        };
        assert_eq!(label(false), Some(PhraseLabel::PhraseLabelOmitted(Marked)));
        assert_eq!(label(true), Some(PhraseLabel::PhraseLabelIncluded(Marked)));
    }

    #[test]
    fn a_phrase_is_read_with_the_article_around_it() {
        let names = |document: &str, query: &str, phrase: &str| -> usize {
            let answer =
                with_source_phrase(document, query, phrase, search(document, query, "", None), false);
            let found = answer.passages.iter().map(|passage| match passage {
                Passage::Phrase(found) => found.hit.names.len(),
                Passage::Hit(hit) => hit.names.len(),
                _ => 0,
            });
            found.sum()
        };
        assert_eq!(names("대전광역시 참전 기록", "참전 기록을 모았다", "제2차 대전 참전 기록"), 0);
        assert_eq!(names("광주광역시 등록 자동차", "경기 광주시 자동차가 늘었다", "광주 등록 자동차"), 0);
        assert_eq!(names("광주광역시 등록 자동차", "자동차가 늘었다", "광주 등록 자동차"), 1);
    }

    #[test]
    fn a_paragraph_found_twice_keeps_the_names_of_both_searches() {
        let (document, query) = ("서울특별시와 보건복지부의 돌봄 조사\n돌봄", "서울의 돌봄 조사");
        let answer =
            with_source_phrase(document, query, "복지부 돌봄", search(document, query, "", None), false);
        let Some(Passage::Phrase(found)) = answer.passages.first() else { panic!("{answer:?}") };
        let names: Vec<_> = found.hit.names.iter().map(|name| name.asked.as_str()).collect();
        assert_eq!((found.phrase_match, names), (PhraseMatch::Both, vec!["서울", "복지부"]));
        assert_eq!(answer.phrase_search, Some(PhraseSearch::Matched));
    }
}
