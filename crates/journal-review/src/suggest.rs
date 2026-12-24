//! Finds registered sources worth comparing with a passage.

mod budget;
mod caution;
mod index;

use crate::json::compare;
use crate::period::Period;
use crate::phase::{Phase, agreement, budget_phase, claim_phase, revision_phase};
use crate::source::Source;
use crate::terms::{Terms, has_digit, terms};
use crate::triage::reports_speech;
use budget::BudgetQuestion;
pub(crate) use index::Index;
use index::IndexedSource;
use journal_source::fiscal;
use journal_source::fiscal_table::{self, AmountMatch, RateMatch};
use journal_source::js::{length, unique};
use journal_source::re;
use serde::{Deserialize, Serialize};

/// The most sources that a passage shows.
const SHOWN: usize = 4;

/// Words that say when or which, and never what a text is about.
fn says_when_or_which(word: &str) -> bool {
    ["올해", "지난해", "내년", "최종", "확정", "자료", "기준", "공개", "현재", "대상", "해당", "실제"]
        .contains(&word)
}

/// A registered source worth comparing with a passage, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceMatch {
    pub id: String,
    pub reason: String,
}

pub(crate) struct Suggestion {
    pub candidates: Vec<SourceMatch>,
    pub caution: Option<String>,
}

/// How well a source answers a question about a sum of public money. Later is better.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum BudgetFit {
    None,
    SameSubject,
    /// A passage states the wanted amount.
    Passage,
    /// A stored table has the wanted cell.
    Cell,
}

struct Match<'s> {
    id: &'s str,
    reason: String,
    score: f64,
    /// The source names another period or another title.
    conflict: bool,
    fit: BudgetFit,
}

fn table(source: &Source) -> fiscal_table::Source<'_> {
    fiscal_table::Source { locator: &source.locator, excerpt: &source.excerpt }
}

/// Suggest sources for a passage and say what is missing.
pub(crate) fn suggest(text: &str, index: &Index) -> Suggestion {
    let mut suggestion = suggest_sources(text, index);
    if !suggestion.candidates.is_empty() {
        let own = caution::source_caution(text, &index.sources);
        suggestion.caution = own.or(suggestion.caution);
    }
    suggestion
}

fn suggest_sources(text: &str, index: &Index) -> Suggestion {
    if reports_speech(text) {
        return suggest_by_words(text, index, true);
    }
    match fiscal_table::registered_rate_question(text) {
        Some(ask) => suggest_rate(&ask, index),
        None => suggest_by_words(text, index, false),
    }
}

/// Suggest tables with the execution rate that a passage asks about.
fn suggest_rate(ask: &fiscal_table::RateQuestion, index: &Index) -> Suggestion {
    let (mut candidates, mut bases) = (vec![], vec![]);
    for IndexedSource { source, .. } in &index.sources {
        let RateMatch::Compatible { value, unit, basis } = ask.compare(table(source)) else { continue };
        bases.push(basis.unwrap_or_default());
        let reason = format!("원표의 집행률 · {value} (단위 {unit}) · {}", source.locator);
        candidates.push(SourceMatch { id: source.id.clone(), reason });
    }
    let bases = unique(bases);
    let none = |caution: &str| Suggestion { candidates: vec![], caution: Some(caution.to_owned()) };
    if bases.len() > 1 {
        return none(
            "등록 자료들의 집행률 분모가 서로 다르거나 일부 표에 빠져 있습니다. 기사에서 어느 예산을 기준으로 삼았는지 확인하세요.",
        );
    }
    if candidates.is_empty() && !index.sources.is_empty() {
        return none(
            "등록 자료에서 이 사업의 회계연도와 집행률 기준이 일치하는 셀을 특정하지 못했습니다. 원자료의 행과 분모를 확인하세요.",
        );
    }
    let no_basis = "선택한 집행률 열에 분모가 적혀 있지 않습니다. 원표 주석에서 기준 예산을 확인하세요.";
    candidates.truncate(SHOWN);
    Suggestion { candidates, caution: bases.contains(&String::new()).then(|| no_basis.to_owned()) }
}

/// The first few words, as a list.
fn listed(words: &[&str]) -> String {
    words.iter().take(4).copied().collect::<Vec<_>>().join(", ")
}

/// What a passage says, for comparing it with each source.
struct Claim<'c> {
    text: &'c str,
    words: &'c Terms,
    phase: Option<Phase>,
    revision: Option<Phase>,
    budget: Option<Phase>,
    /// `None` when the passage names an interval.
    period: Option<Period>,
    /// The word that the passage names in each title slot of the index.
    title_words: Vec<Option<&'c String>>,
    /// The longer quotations of a passage that reports speech.
    quotes: Vec<&'c str>,
    question: Option<BudgetQuestion<'c>>,
}

impl<'c> Claim<'c> {
    fn read(text: &'c str, words: &'c Terms, index: &'c Index, speech: bool) -> Self {
        let quoted = if speech { re!(r#"“([^”]+)”|"([^"]+)""#).match_all(text) } else { vec![] };
        let quotes = quoted.iter().filter_map(|m| m.get(1).or(m.get(2))).filter(|quote| length(quote) >= 6);
        Self {
            text,
            words,
            phase: claim_phase(text),
            revision: revision_phase(text),
            budget: budget_phase(text),
            period: Period::read(text),
            title_words: index.asked(words),
            quotes: quotes.collect(),
            question: if speech { None } else { BudgetQuestion::read(text, words) },
        }
    }

    /// `None` when the source shares nothing but figures and dates.
    fn compare<'s>(&self, candidate: &'s IndexedSource) -> Option<Match<'s>> {
        let source = candidate.source;
        let telling =
            |word: &&str| re!(r"\p{L}").test(word) && !re!(r"^\d").test(word) && !says_when_or_which(word);
        let exact = source.excerpt.contains(self.text)
            || (length(&source.excerpt) >= 6 && self.text.contains(source.excerpt.as_str()));
        let words = self.words.ordered.iter().map(String::as_str);
        let common: Vec<&str> = words.filter(|word| candidate.words.has(word)).collect();
        if !exact && !common.iter().any(telling) {
            return None;
        }
        let mut found = Match {
            id: &source.id,
            reason: if exact {
                "입력 문장과 같은 구절".to_owned()
            } else {
                format!("함께 나온 표현 · {}", listed(&common))
            },
            score: self.score(candidate, &common, exact),
            conflict: self.conflicts(candidate),
            fit: BudgetFit::None,
        };
        let question = self.question.as_ref().filter(|ask| !found.conflict && ask.same_subject(candidate));
        let Some(ask) = question else { return Some(found) };
        let passages = ask.passages(candidate);
        found.fit = if passages.is_empty() { BudgetFit::SameSubject } else { BudgetFit::Passage };
        if found.fit == BudgetFit::Passage {
            let in_passage = |word: &&str| passages.iter().any(|passage| passage.words.has(word));
            let common: Vec<_> = common.into_iter().filter(in_passage).collect();
            found.reason = format!("예산 단계 · {}", fiscal::label(ask.stage));
            if !common.is_empty() {
                found.reason += &format!(" / 해당 구절과 겹친 표현 · {}", listed(&common));
            }
        }
        Some(found)
    }

    fn score(&self, candidate: &IndexedSource, common: &[&str], exact: bool) -> f64 {
        let IndexedSource { source, heading, .. } = candidate;
        // Absolute figure agreement is weak evidence. A conflicting figure can answer the same question.
        let weight = |word: &&str| {
            (if has_digit(word) { 0.5 } else { 1.0 }) + (if heading.has(word) { 0.75 } else { 0.0 })
        };
        let speech_record = re!(r"발언|속기|녹취|회의록|연설|회견|인터뷰|성명|입장문|답변서");
        let quoted_speech = self.quotes.iter().any(|quote| source.excerpt.contains(quote))
            && speech_record.test(&source.heading());
        let several = common.len() >= 2;
        let mut agreed = 0;
        if several {
            agreed += 3 * agreement(self.phase, candidate.phase);
            agreed += 2 * agreement(self.revision, candidate.revision);
        }
        if several || common.iter().any(|word| heading.has(word)) {
            agreed += 3 * agreement(self.budget, candidate.budget);
        }
        common.iter().map(weight).sum::<f64>()
            + f64::from(agreed)
            + if exact || quoted_speech { 4.0 } else { 0.0 }
    }

    /// Whether the source is about another period, or about what another title names.
    fn conflicts(&self, candidate: &IndexedSource) -> bool {
        let mut named = candidate.title_slots.iter().filter_map(|slot| self.title_words[*slot]);
        let periods = self.period.as_ref().zip(candidate.period.as_ref());
        periods.is_some_and(|(own, other)| own.conflicts(other))
            || named.any(|word| !candidate.words.has(word))
    }
}

/// Suggest sources that share words with a passage.
fn suggest_by_words(text: &str, index: &Index, speech: bool) -> Suggestion {
    let words = terms(text, false);
    let claim = Claim::read(text, &words, index, speech);
    let cell_question = if speech { None } else { fiscal_table::registered_amount_question(text) };
    let (mut matches, mut excluded_cell) = (Vec::<Match>::new(), false);
    for candidate in &index.sources {
        let source = candidate.source;
        match cell_question.as_ref().and_then(|ask| ask.compare(table(source))) {
            Some(AmountMatch::Compatible { cell }) => {
                let position = &cell.position;
                let reason = format!(
                    "저장한 표의 {} · 원문 표기 {} (단위 {}) · {}",
                    position.heading, position.value, cell.unit, source.locator
                );
                matches.push(Match {
                    id: &source.id,
                    reason,
                    score: 0.0,
                    conflict: false,
                    fit: BudgetFit::Cell,
                });
            }
            Some(AmountMatch::Incompatible) => excluded_cell = true,
            None => matches.extend(claim.compare(candidate)),
        }
    }
    matches.sort_by(|a, b| {
        (a.conflict.cmp(&b.conflict))
            .then(b.fit.cmp(&a.fit))
            .then(b.score.total_cmp(&a.score))
            .then_with(|| compare(a.id, b.id))
    });
    let caution = match &claim.question {
        Some(ask) if !matches.is_empty() && matches.iter().all(|m| m.fit < BudgetFit::Passage) => {
            Some(fiscal::gap(ask.stage))
        }
        _ if matches.is_empty() && excluded_cell => Some(
            "등록한 표의 원문에서 이 연도·항목·예산 단계의 셀을 특정할 수 없습니다. 원표에서 열을 확인하세요.".into(),
        ),
        _ => None,
    };
    let shown = matches.into_iter().take(SHOWN);
    Suggestion {
        candidates: shown.map(|m| SourceMatch { id: m.id.to_owned(), reason: m.reason }).collect(),
        caution,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(id: &str, title: &str, excerpt: &str) -> Source {
        Source {
            id: id.into(),
            title: Some(title.into()),
            locator: "1쪽".into(),
            excerpt: excerpt.into(),
            ..Source::default()
        }
    }

    fn ids(text: &str, sources: &[Source]) -> Vec<String> {
        suggest(text, &Index::new(sources)).candidates.into_iter().map(|m| m.id).collect()
    }

    #[test]
    fn the_source_with_the_same_words_comes_first() {
        let sources = [
            source("a", "도로 현황", "도로 정비"),
            source("b", "도서관 현황", "도서관 이용자는 50명이다"),
            source("c", "도서관 현황", "도서관 휴관"),
        ];
        assert_eq!(ids("도서관 이용자는 50명이다.", &sources), ["b", "c"]);
    }

    #[test]
    fn a_source_for_another_year_or_place_comes_last() {
        let sources = [
            source("a", "2023년 북구 도서관 이용자", "이용자 50명"),
            source("b", "2024년 남구 도서관", "이용자"),
        ];
        assert_eq!(ids("2024년 도서관 이용자는 50명이다.", &sources), ["b", "a"]);
    }

    #[test]
    fn a_budget_question_without_an_answer_has_a_caution() {
        let sources = [source("a", "도서관 사업", "도서관 요구액 7억 원")];
        let suggestion = suggest("도서관 결산액은 7억 원이다.", &Index::new(&sources));
        assert_eq!(suggestion.candidates.len(), 1);
        assert_eq!(suggestion.caution, Some(fiscal::gap(fiscal::Stage::Spent)));
    }

    #[test]
    fn a_figure_alone_is_not_a_shared_subject() {
        assert!(ids("참여자는 50명이다.", &[source("a", "", "50 기준")]).is_empty());
    }
}
